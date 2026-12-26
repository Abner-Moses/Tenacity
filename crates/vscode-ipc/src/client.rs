//! `ChannelClient` from ipc.ts: calls and listens to channels the other side serves.
//!
//! Requests made before the other side's `Initialize` are queued, a dropped call sends
//! `PromiseCancel`, and a dropped event stream sends `EventDispose`, all like upstream.

use std::collections::HashMap;
use std::pin::Pin;
use std::sync::atomic::{AtomicI32, Ordering};
use std::sync::{Arc, Mutex};
use std::task::{Context, Poll};

use futures::channel::{mpsc, oneshot};
use futures::future::{BoxFuture, FutureExt, ready};
use futures::stream::{Stream, StreamExt};

use crate::message::{Request, Response};
use crate::server::{CallError, EventStream, Sink};
use crate::value::Value;

#[derive(Default)]
struct State {
	/// Requests made before `Initialize`; `None` once it arrived.
	outbox: Option<Vec<Vec<u8>>>,
	calls: HashMap<i32, oneshot::Sender<Result<Value, CallError>>>,
	events: HashMap<i32, mpsc::UnboundedSender<Value>>,
	closed: bool,
}

pub struct ChannelClient {
	sink: Sink,
	next_id: AtomicI32,
	state: Mutex<State>,
}

impl ChannelClient {
	/// `sink` sends one message to the other side; its replies go to `handle`.
	pub fn new(sink: impl Fn(Vec<u8>) + Send + Sync + 'static) -> Arc<Self> {
		Self::with_sink(Arc::new(sink))
	}

	pub(crate) fn with_sink(sink: Sink) -> Arc<Self> {
		Arc::new(Self { sink, next_id: AtomicI32::new(1), state: Mutex::new(State { outbox: Some(Vec::new()), ..State::default() }) })
	}

	pub fn handle(&self, response: Response) {
		let mut state = self.state.lock().unwrap();
		let (id, result) = match response {
			Response::Initialize => {
				for request in state.outbox.take().into_iter().flatten() {
					(self.sink)(request);
				}
				return;
			}
			Response::EventFire { id, data } => {
				if let Some(tx) = state.events.get(&id) {
					let _ = tx.unbounded_send(data);
				}
				return;
			}
			Response::PromiseSuccess { id, data } => (id, Ok(data)),
			Response::PromiseError { id, error } => (id, Err(CallError::Error(error))),
			Response::PromiseErrorObj { id, data } => (id, Err(CallError::Value(data))),
		};
		if let Some(tx) = state.calls.remove(&id) {
			let _ = tx.send(result);
		}
	}

	/// The other side is gone: fails what is waiting and every later request.
	pub fn close(&self) {
		let mut state = self.state.lock().unwrap();
		*state = State { closed: true, ..State::default() };
	}

	fn send(&self, request: &Request) {
		let bytes = request.encode();
		if let Some(outbox) = &mut self.state.lock().unwrap().outbox {
			return outbox.push(bytes);
		}
		(self.sink)(bytes);
	}

	/// `channel.command(arg)`. The request is sent now, not at the first poll.
	pub fn call(self: &Arc<Self>, channel: &str, command: &str, arg: Value) -> BoxFuture<'static, Result<Value, CallError>> {
		let id = self.next_id.fetch_add(1, Ordering::Relaxed);
		let (tx, rx) = oneshot::channel();
		{
			let mut state = self.state.lock().unwrap();
			if state.closed {
				return ready(Err(closed())).boxed();
			}
			state.calls.insert(id, tx);
		}
		self.send(&Request::Promise { id, channel: channel.into(), name: command.into(), arg });
		let cancel = Cancel { id, client: self.clone() };
		async move {
			let _cancel = cancel;
			rx.await.unwrap_or_else(|_| Err(closed()))
		}
		.boxed()
	}

	/// Subscribes to `channel.event(arg)`. The stream ends when the other side is gone.
	pub fn listen(self: &Arc<Self>, channel: &str, event: &str, arg: Value) -> Result<EventStream, CallError> {
		let id = self.next_id.fetch_add(1, Ordering::Relaxed);
		let (tx, rx) = mpsc::unbounded();
		{
			let mut state = self.state.lock().unwrap();
			if state.closed {
				return Err(closed());
			}
			state.events.insert(id, tx);
		}
		self.send(&Request::EventListen { id, channel: channel.into(), name: event.into(), arg });
		Ok(Events { id, client: self.clone(), rx }.boxed())
	}
}

fn closed() -> CallError {
	CallError::message("connection closed")
}

/// Dropping a pending call sends `PromiseCancel`.
struct Cancel {
	id: i32,
	client: Arc<ChannelClient>,
}

impl Drop for Cancel {
	fn drop(&mut self) {
		let pending = self.client.state.lock().unwrap().calls.remove(&self.id).is_some();
		if pending {
			self.client.send(&Request::PromiseCancel { id: self.id });
		}
	}
}

/// One subscription; dropping it sends `EventDispose`.
struct Events {
	id: i32,
	client: Arc<ChannelClient>,
	rx: mpsc::UnboundedReceiver<Value>,
}

impl Stream for Events {
	type Item = Value;
	fn poll_next(mut self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<Option<Value>> {
		self.rx.poll_next_unpin(cx)
	}
}

impl Drop for Events {
	fn drop(&mut self) {
		let listening = self.client.state.lock().unwrap().events.remove(&self.id).is_some();
		if listening {
			self.client.send(&Request::EventDispose { id: self.id });
		}
	}
}

#[cfg(test)]
mod tests {
	use super::*;
	use crate::message::ErrorData;

	/// A client and the requests it sent.
	fn setup() -> (Arc<ChannelClient>, std::sync::mpsc::Receiver<Request>) {
		let (tx, rx) = std::sync::mpsc::channel();
		(ChannelClient::new(move |bytes| tx.send(Request::decode(&bytes).unwrap()).unwrap()), rx)
	}

	#[tokio::test]
	async fn requests_wait_for_initialize_in_order() {
		let (client, sent) = setup();
		let call = client.call("c", "one", Value::Undefined);
		let mut events = client.listen("c", "two", Value::Undefined).unwrap();
		assert!(sent.try_recv().is_err());
		client.handle(Response::Initialize);
		assert!(matches!(sent.try_recv().unwrap(), Request::Promise { id: 1, .. }));
		assert!(matches!(sent.try_recv().unwrap(), Request::EventListen { id: 2, .. }));
		client.handle(Response::EventFire { id: 2, data: Value::Int(7) });
		client.handle(Response::PromiseSuccess { id: 1, data: Value::Int(5) });
		assert_eq!(call.await, Ok(Value::Int(5)));
		assert_eq!(events.next().await, Some(Value::Int(7)));
	}

	#[tokio::test]
	async fn errors_keep_their_kind_and_unknown_ids_are_ignored() {
		let (client, _sent) = setup();
		let (error, object) = (client.call("c", "a", Value::Undefined), client.call("c", "b", Value::Undefined));
		client.handle(Response::PromiseSuccess { id: 999, data: Value::Undefined });
		client.handle(Response::EventFire { id: 1, data: Value::Undefined });
		let data = ErrorData { message: "m".into(), name: "N".into(), stack: None };
		client.handle(Response::PromiseError { id: 1, error: data.clone() });
		client.handle(Response::PromiseErrorObj { id: 2, data: Value::Int(7) });
		assert_eq!(error.await, Err(CallError::Error(data)));
		assert_eq!(object.await, Err(CallError::Value(Value::Int(7))));
	}

	#[tokio::test]
	async fn dropping_cancels_only_what_is_pending() {
		let (client, sent) = setup();
		client.handle(Response::Initialize);
		let done = client.call("c", "done", Value::Undefined);
		client.handle(Response::PromiseSuccess { id: 1, data: Value::Undefined });
		done.await.unwrap();
		drop(client.call("c", "pending", Value::Undefined));
		drop(client.listen("c", "event", Value::Undefined).unwrap());
		let sent: Vec<_> = sent.try_iter().skip(1).collect();
		assert!(matches!(sent[..], [Request::Promise { id: 2, .. }, Request::PromiseCancel { id: 2 }, Request::EventListen { id: 3, .. }, Request::EventDispose { id: 3 }]), "{sent:?}");
	}

	#[tokio::test]
	async fn close_fails_waiting_and_later_requests() {
		let (client, _sent) = setup();
		let call = client.call("c", "x", Value::Undefined);
		let mut events = client.listen("c", "e", Value::Undefined).unwrap();
		client.close();
		assert!(call.await.is_err());
		assert_eq!(events.next().await, None);
		assert!(client.call("c", "x", Value::Undefined).await.is_err());
		assert!(client.listen("c", "e", Value::Undefined).is_err());
	}
}
