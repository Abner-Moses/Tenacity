//! `ChannelServer` from ipc.ts: receives requests from a TS `ChannelClient`, routes them to
//! registered channels, and sends replies and events back.
//!
//! Differences from upstream, on purpose:
//! - Upstream queues requests for channels that are not registered yet (1 s timeout). Rust
//!   registers every channel before the window connects, so an unknown channel is answered
//!   with an error right away.
//! - The connection context (upstream `TContext`, a string like `window:1`) is a `String`.

use std::collections::HashMap;
use std::future::Future;
use std::sync::atomic::{AtomicI32, Ordering};
use std::sync::{Arc, Mutex};

use futures::future::BoxFuture;
use futures::stream::{BoxStream, StreamExt};
use tokio::runtime::Handle;
use tokio::sync::oneshot;
use tokio::task::AbortHandle;

use crate::message::{ErrorData, Request, Response};
use crate::value::{DecodeError, Reader, Value};

/// Event payloads for one `listen` subscription. Dropping the stream unsubscribes.
pub type EventStream = BoxStream<'static, Value>;

/// A failed call. `Error` becomes a JS `Error` on the client (with `name` kept, which the
/// workbench uses for file-system error codes); `Value` mirrors throwing a non-Error value.
#[derive(Debug, Clone, PartialEq)]
pub enum CallError {
	Error(ErrorData),
	Value(Value),
}

impl CallError {
	pub fn new(name: impl Into<String>, message: impl Into<String>) -> Self {
		CallError::Error(ErrorData { message: message.into(), name: name.into(), stack: None })
	}

	pub fn message(message: impl Into<String>) -> Self {
		Self::new("Error", message)
	}

	/// For channels and commands we have not ported yet. Fails loudly so gaps are obvious.
	pub fn not_implemented(channel: &str, command: &str) -> Self {
		Self::new("NotImplemented", format!("Tenacity: '{channel}.{command}' is not implemented yet"))
	}
}

/// One named service, the Rust side of a TS `IServerChannel`.
pub trait ServerChannel: Send + Sync + 'static {
	/// `call(ctx, command, arg)`. The future is aborted if the client cancels.
	fn call(&self, ctx: &str, command: &str, arg: Value) -> BoxFuture<'static, Result<Value, CallError>>;

	/// `listen(ctx, event, arg)`. Return `Err` for unknown events.
	fn listen(&self, ctx: &str, event: &str, arg: Value) -> Result<EventStream, CallError> {
		let _ = (ctx, arg);
		Err(CallError::message(format!("Unknown event: {event}")))
	}
}

type Sink = Arc<dyn Fn(Vec<u8>) + Send + Sync>;

pub struct ChannelServer {
	ctx: String,
	channels: Mutex<HashMap<String, Arc<dyn ServerChannel>>>,
	active: Arc<Mutex<HashMap<i32, AbortHandle>>>,
	/// Calls main made to the renderer's channels, waiting for their response frame.
	pending: Mutex<HashMap<i32, oneshot::Sender<Result<Value, CallError>>>>,
	next_id: AtomicI32,
	sink: Sink,
	runtime: Handle,
}

impl ChannelServer {
	/// Creates the server and sends `Initialize`, as the TS constructor does.
	pub fn new(ctx: impl Into<String>, runtime: Handle, sink: impl Fn(Vec<u8>) + Send + Sync + 'static) -> Arc<Self> {
		let server = Arc::new(ChannelServer {
			ctx: ctx.into(),
			channels: Mutex::default(),
			active: Arc::default(),
			pending: Mutex::default(),
			next_id: AtomicI32::new(1),
			sink: Arc::new(sink),
			runtime,
		});
		server.send(Response::Initialize);
		server
	}

	pub fn register(&self, name: impl Into<String>, channel: Arc<dyn ServerChannel>) {
		self.channels.lock().unwrap().insert(name.into(), channel);
	}

	/// Calls `channel.command(arg)` on the renderer's own `ChannelServer` (upstream's
	/// `ChannelClient.getChannel(..).call`). The request is sent now; the future resolves when
	/// the response frame reaches `handle`.
	// shortcut: no cancel frame when the future is dropped and no wait for the renderer's
	// Initialize; add them if a caller needs cancellation or races channel registration.
	pub fn call(&self, channel: &str, command: &str, arg: Value) -> impl Future<Output = Result<Value, CallError>> + use<> {
		let id = self.next_id.fetch_add(1, Ordering::Relaxed);
		let (tx, rx) = oneshot::channel();
		self.pending.lock().unwrap().insert(id, tx);
		(self.sink)(Request::Promise { id, channel: channel.into(), name: command.into(), arg }.encode());
		async move { rx.await.unwrap_or_else(|_| Err(CallError::message("connection closed"))) }
	}

	fn on_response(&self, response: Response) {
		let (id, result) = match response {
			Response::PromiseSuccess { id, data } => (id, Ok(data)),
			Response::PromiseError { id, error } => (id, Err(CallError::Error(error))),
			Response::PromiseErrorObj { id, data } => (id, Err(CallError::Value(data))),
			_ => return,
		};
		if let Some(tx) = self.pending.lock().unwrap().remove(&id) {
			let _ = tx.send(result);
		}
	}

	fn send(&self, response: Response) {
		(self.sink)(response.encode());
	}

	fn channel(&self, name: &str) -> Option<Arc<dyn ServerChannel>> {
		self.channels.lock().unwrap().get(name).cloned()
	}

	/// Feeds one incoming message from the client. The renderer's `IPCClient` also sends its
	/// context string first and its own `ChannelServer`'s `Initialize`; neither needs an answer
	/// (upstream's main reads the first and hands the second to a client Rust doesn't have).
	pub fn handle(self: &Arc<Self>, bytes: &[u8]) -> Result<(), DecodeError> {
		let mut reader = Reader::new(bytes);
		let header = match Value::decode(&mut reader)? {
			Value::String(_) => return Ok(()),
			Value::Array(header) => header,
			_ => return Err(DecodeError::Header("header is not an array")),
		};
		let body = Value::decode(&mut reader)?;
		match header.first().and_then(Value::as_int) {
			Some(200) => return Ok(()),
			Some(201..=204) => {
				self.on_response(Response::from_parts(header, body)?);
				return Ok(());
			}
			_ => {}
		}
		match Request::from_parts(header, body)? {
			Request::Promise { id, channel, name, arg } => self.on_promise(id, &channel, &name, arg),
			Request::EventListen { id, channel, name, arg } => self.on_listen(id, &channel, &name, arg),
			Request::PromiseCancel { id } | Request::EventDispose { id } => {
				if let Some(handle) = self.active.lock().unwrap().remove(&id) {
					handle.abort();
				}
			}
		}
		Ok(())
	}

	/// Tracks a request's task. Upstream overwrites a repeated id and orphans the old request;
	/// we abort the old one so its task can't run forever.
	fn track(active: &mut HashMap<i32, AbortHandle>, id: i32, handle: AbortHandle) {
		if let Some(old) = active.insert(id, handle) {
			old.abort();
		}
	}

	fn on_promise(self: &Arc<Self>, id: i32, channel_name: &str, command: &str, arg: Value) {
		let Some(channel) = self.channel(channel_name) else {
			let error = CallError::message(format!("Unknown channel: {channel_name}"));
			return self.send(error_response(id, error));
		};
		let future = channel.call(&self.ctx, command, arg);
		// The sink and the map, not the server: a call that never resolves would keep the server
		// alive forever, and only `Drop` aborts tasks.
		let sink = Arc::clone(&self.sink);
		let active_map = Arc::clone(&self.active);
		// Hold the map lock across spawn + insert so the task can't finish and remove its id
		// before the id is inserted.
		let mut active = self.active.lock().unwrap();
		let task = self.runtime.spawn(async move {
			let response = match future.await {
				Ok(data) => Response::PromiseSuccess { id, data },
				Err(error) => error_response(id, error),
			};
			// Remove only our own entry: a reused id may already belong to a newer task.
			let mut active = active_map.lock().unwrap();
			if active.get(&id).is_some_and(|h| h.id() == tokio::task::id()) {
				active.remove(&id);
			}
			drop(active);
			sink(response.encode());
		});
		Self::track(&mut active, id, task.abort_handle());
	}

	fn on_listen(self: &Arc<Self>, id: i32, channel_name: &str, event: &str, arg: Value) {
		// Upstream throws here (an unhandled, logged error on the server); we log and don't subscribe.
		let Some(channel) = self.channel(channel_name) else {
			return eprintln!("ipc: listen on unknown channel '{channel_name}' (event '{event}')");
		};
		let mut stream = match channel.listen(&self.ctx, event, arg) {
			Ok(stream) => stream,
			Err(e) => return eprintln!("ipc: '{channel_name}' can't listen to '{event}': {e:?}"),
		};
		// The sink, not the server: an endless stream holding the server would keep it alive
		// forever, and only `Drop` aborts subscriptions.
		let sink = Arc::clone(&self.sink);
		let task = self.runtime.spawn(async move {
			while let Some(data) = stream.next().await {
				sink(Response::EventFire { id, data }.encode());
			}
		});
		Self::track(&mut self.active.lock().unwrap(), id, task.abort_handle());
	}
}

fn error_response(id: i32, error: CallError) -> Response {
	match error {
		CallError::Error(error) => Response::PromiseError { id, error },
		CallError::Value(data) => Response::PromiseErrorObj { id, data },
	}
}

impl Drop for ChannelServer {
	fn drop(&mut self) {
		for (_, handle) in self.active.lock().unwrap().drain() {
			handle.abort();
		}
	}
}

#[cfg(test)]
mod tests {
	use super::*;
	use futures::FutureExt;
	use std::time::Duration;
	use tokio::sync::mpsc;

	struct Echo;

	static HANGING: Mutex<Vec<oneshot::Receiver<()>>> = Mutex::new(Vec::new());
	static FOREVER: Mutex<Vec<futures::channel::mpsc::UnboundedSender<Value>>> = Mutex::new(Vec::new());

	impl ServerChannel for Echo {
		fn call(&self, ctx: &str, command: &str, arg: Value) -> BoxFuture<'static, Result<Value, CallError>> {
			if command == "hang" {
				let (tx, rx) = oneshot::channel::<()>();
				HANGING.lock().unwrap().push(rx);
				// Holds `tx` until the call is aborted.
				return async move {
					let _tx = tx;
					std::future::pending().await
				}
				.boxed();
			}
			let ctx = ctx.to_owned();
			let command = command.to_owned();
			async move {
				match command.as_str() {
					"echo" => Ok(arg),
					"ctx" => Ok(Value::String(ctx)),
					"slow" => {
						tokio::time::sleep(Duration::from_secs(60)).await;
						Ok(Value::Undefined)
					}
					other => Err(CallError::not_implemented("echo", other)),
				}
			}
			.boxed()
		}

		fn listen(&self, _ctx: &str, event: &str, _arg: Value) -> Result<EventStream, CallError> {
			match event {
				"onTick" => Ok(futures::stream::iter([1, 2, 3].map(Value::Int)).boxed()),
				"onForever" => {
					let (tx, rx) = futures::channel::mpsc::unbounded();
					FOREVER.lock().unwrap().push(tx);
					Ok(rx.boxed())
				}
				other => Err(CallError::message(format!("Unknown event: {other}"))),
			}
		}
	}

	async fn setup() -> (Arc<ChannelServer>, mpsc::UnboundedReceiver<Response>) {
		let (tx, rx) = mpsc::unbounded_channel();
		let server = ChannelServer::new("window:1", Handle::current(), move |bytes| {
			tx.send(Response::decode(&bytes).unwrap()).unwrap();
		});
		server.register("echo", Arc::new(Echo));
		(server, rx)
	}

	#[tokio::test]
	async fn initialize_call_error_and_unknown_channel() {
		let (server, mut rx) = setup().await;
		assert_eq!(rx.recv().await.unwrap(), Response::Initialize);

		let req = |id, channel: &str, name: &str| Request::Promise { id, channel: channel.into(), name: name.into(), arg: Value::Int(id) }.encode();

		// The client's context string and its own Initialize are accepted without a reply.
		let mut hello = Vec::new();
		Value::String("window:1".into()).encode(&mut hello);
		server.handle(&hello).unwrap();
		server.handle(&Response::Initialize.encode()).unwrap();

		server.handle(&req(1, "echo", "echo")).unwrap();
		assert_eq!(rx.recv().await.unwrap(), Response::PromiseSuccess { id: 1, data: Value::Int(1) });

		server.handle(&req(2, "echo", "ctx")).unwrap();
		assert_eq!(rx.recv().await.unwrap(), Response::PromiseSuccess { id: 2, data: Value::String("window:1".into()) });

		server.handle(&req(3, "echo", "missing")).unwrap();
		match rx.recv().await.unwrap() {
			Response::PromiseError { id: 3, error } => assert_eq!(error.name, "NotImplemented"),
			other => panic!("unexpected {other:?}"),
		}

		server.handle(&req(4, "nope", "x")).unwrap();
		assert!(matches!(rx.recv().await.unwrap(), Response::PromiseError { id: 4, .. }));
	}

	#[tokio::test]
	async fn call_resolves_with_response_frames() {
		// `setup`'s sink decodes frames as responses; here we need to read request frames.
		let (tx, mut raw) = mpsc::unbounded_channel();
		let server2 = ChannelServer::new("w", Handle::current(), move |b| tx.send(b).unwrap());
		raw.recv().await.unwrap(); // Initialize
		let ok = server2.call("url", "handleURL", Value::String("x".into()));
		let err = server2.call("url", "boom", Value::Undefined);
		let obj = server2.call("url", "obj", Value::Undefined);
		let mut ids = Vec::new();
		for _ in 0..3 {
			match Request::decode(&raw.recv().await.unwrap()).unwrap() {
				Request::Promise { id, channel, .. } => {
					assert_eq!(channel, "url");
					ids.push(id);
				}
				other => panic!("unexpected {other:?}"),
			}
		}

		// Unknown id and EventFire are ignored.
		server2.handle(&Response::PromiseSuccess { id: 999, data: Value::Undefined }.encode()).unwrap();
		server2.handle(&Response::EventFire { id: ids[0], data: Value::Undefined }.encode()).unwrap();
		server2.handle(&Response::PromiseSuccess { id: ids[0], data: Value::Int(5) }.encode()).unwrap();
		let e = ErrorData { message: "m".into(), name: "N".into(), stack: None };
		server2.handle(&Response::PromiseError { id: ids[1], error: e.clone() }.encode()).unwrap();
		server2.handle(&Response::PromiseErrorObj { id: ids[2], data: Value::Int(7) }.encode()).unwrap();

		assert_eq!(ok.await, Ok(Value::Int(5)));
		assert_eq!(err.await, Err(CallError::Error(e)));
		assert_eq!(obj.await, Err(CallError::Value(Value::Int(7))));
	}

	#[tokio::test]
	async fn cancel_aborts_the_call() {
		let (server, mut rx) = setup().await;
		rx.recv().await.unwrap();
		server.handle(&Request::Promise { id: 9, channel: "echo".into(), name: "slow".into(), arg: Value::Undefined }.encode()).unwrap();
		server.handle(&Request::PromiseCancel { id: 9 }.encode()).unwrap();
		assert!(server.active.lock().unwrap().is_empty());
		// Nothing is ever sent for a cancelled call (upstream behaves the same).
		assert!(tokio::time::timeout(Duration::from_millis(50), rx.recv()).await.is_err());
	}

	#[tokio::test]
	async fn events_are_forwarded() {
		let (server, mut rx) = setup().await;
		rx.recv().await.unwrap();
		server.handle(&Request::EventListen { id: 5, channel: "echo".into(), name: "onTick".into(), arg: Value::Undefined }.encode()).unwrap();
		for i in 1..=3 {
			assert_eq!(rx.recv().await.unwrap(), Response::EventFire { id: 5, data: Value::Int(i) });
		}
	}

	#[tokio::test]
	async fn dropping_the_server_ends_endless_subscriptions() {
		let (server, mut rx) = setup().await;
		rx.recv().await.unwrap();
		let listen = |id| Request::EventListen { id, channel: "echo".into(), name: "onForever".into(), arg: Value::Undefined }.encode();
		server.handle(&listen(6)).unwrap();
		// A repeated id aborts the earlier subscription.
		server.handle(&listen(6)).unwrap();
		let senders: Vec<_> = std::mem::take(&mut *FOREVER.lock().unwrap());
		assert_eq!(senders.len(), 2);
		senders[1].unbounded_send(Value::Int(1)).unwrap();
		assert_eq!(rx.recv().await.unwrap(), Response::EventFire { id: 6, data: Value::Int(1) });
		drop(server);
		tokio::time::timeout(Duration::from_secs(1), async {
			while !senders.iter().all(|s| s.is_closed()) {
				tokio::task::yield_now().await;
			}
		})
		.await
		.expect("subscriptions end when the server drops");
	}

	#[tokio::test]
	async fn dropping_the_server_ends_never_resolving_calls() {
		let (server, mut rx) = setup().await;
		rx.recv().await.unwrap();
		server.handle(&Request::Promise { id: 7, channel: "echo".into(), name: "hang".into(), arg: Value::Undefined }.encode()).unwrap();
		let weak = Arc::downgrade(&server);
		let observers: Vec<_> = std::mem::take(&mut *HANGING.lock().unwrap());
		assert_eq!(observers.len(), 1);
		drop(server);
		assert!(weak.upgrade().is_none(), "the pending call must not keep the server alive");
		for o in observers {
			tokio::time::timeout(Duration::from_secs(1), o).await.expect("call is aborted").unwrap_err();
		}
	}

	#[tokio::test]
	async fn a_finished_old_call_keeps_the_reused_ids_new_entry() {
		let (server, mut rx) = setup().await;
		rx.recv().await.unwrap();
		let req = |name: &str| Request::Promise { id: 3, channel: "echo".into(), name: name.into(), arg: Value::Int(1) }.encode();
		server.handle(&req("slow")).unwrap();
		server.handle(&req("slow")).unwrap();
		assert_eq!(server.active.lock().unwrap().len(), 1);
		server.handle(&req("echo")).unwrap();
		assert_eq!(rx.recv().await.unwrap(), Response::PromiseSuccess { id: 3, data: Value::Int(1) });
		assert!(server.active.lock().unwrap().is_empty());
	}
}
