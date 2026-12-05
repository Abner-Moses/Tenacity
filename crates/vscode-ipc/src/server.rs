//! `ChannelServer` from ipc.ts: receives requests from a TS `ChannelClient`, routes them to
//! registered channels, and sends replies and events back.
//!
//! Differences from upstream, on purpose:
//! - Upstream queues requests for channels that are not registered yet (1 s timeout). Rust
//!   registers every channel before the window connects, so an unknown channel is answered
//!   with an error right away.
//! - The connection context (upstream `TContext`, a string like `window:1`) is a `String`.

use std::collections::HashMap;
use std::sync::{Arc, Mutex};

use futures::future::BoxFuture;
use futures::stream::{BoxStream, StreamExt};
use tokio::runtime::Handle;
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
	active: Mutex<HashMap<i32, AbortHandle>>,
	sink: Sink,
	runtime: Handle,
}

impl ChannelServer {
	/// Creates the server and sends `Initialize`, as the TS constructor does.
	pub fn new(ctx: impl Into<String>, runtime: Handle, sink: impl Fn(Vec<u8>) + Send + Sync + 'static) -> Arc<Self> {
		let server = Arc::new(ChannelServer {
			ctx: ctx.into(),
			channels: Mutex::default(),
			active: Mutex::default(),
			sink: Arc::new(sink),
			runtime,
		});
		server.send(Response::Initialize);
		server
	}

	pub fn register(&self, name: impl Into<String>, channel: Arc<dyn ServerChannel>) {
		self.channels.lock().unwrap().insert(name.into(), channel);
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
		match Value::decode(&mut Reader::new(bytes))? {
			Value::String(_) => return Ok(()),
			Value::Array(header) if header.first().and_then(Value::as_int) == Some(200) => return Ok(()),
			_ => {}
		}
		match Request::decode(bytes)? {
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

	fn on_promise(self: &Arc<Self>, id: i32, channel_name: &str, command: &str, arg: Value) {
		let Some(channel) = self.channel(channel_name) else {
			let error = CallError::message(format!("Unknown channel: {channel_name}"));
			return self.send(error_response(id, error));
		};
		let future = channel.call(&self.ctx, command, arg);
		let server = Arc::clone(self);
		// Hold the map lock across spawn + insert so the task can't finish and remove its id
		// before the id is inserted.
		let mut active = self.active.lock().unwrap();
		let task = self.runtime.spawn(async move {
			let response = match future.await {
				Ok(data) => Response::PromiseSuccess { id, data },
				Err(error) => error_response(id, error),
			};
			server.active.lock().unwrap().remove(&id);
			server.send(response);
		});
		active.insert(id, task.abort_handle());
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
		let server = Arc::clone(self);
		let task = self.runtime.spawn(async move {
			while let Some(data) = stream.next().await {
				server.send(Response::EventFire { id, data });
			}
		});
		self.active.lock().unwrap().insert(id, task.abort_handle());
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
		for (_, handle) in self.active.get_mut().unwrap().drain() {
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

	impl ServerChannel for Echo {
		fn call(&self, ctx: &str, command: &str, arg: Value) -> BoxFuture<'static, Result<Value, CallError>> {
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
}
