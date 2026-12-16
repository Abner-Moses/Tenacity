//! `extensionhostdebugservice` channel. Port of `ExtensionHostDebugBroadcastChannel`
//! (`platform/debug/common/extensionHostDebugIpc.ts`): relays a debug session's close / reload /
//! terminate / attach requests from one window to every window listening.

use std::sync::{LazyLock, Mutex};

use futures::channel::mpsc::{UnboundedSender, unbounded};
use futures::future::{BoxFuture, FutureExt, ready};
use futures::stream::StreamExt;
use serde_json::{Value as Json, json};
use vscode_ipc::{CallError, EventStream, ServerChannel, Value};

const EVENTS: [&str; 4] = ["close", "reload", "terminate", "attach"];

/// Windows share one hub, so a request in one window reaches the others' listeners.
type Listeners = Vec<(&'static str, UnboundedSender<Value>)>;

static LISTENERS: LazyLock<Mutex<Listeners>> = LazyLock::new(Mutex::default);

fn fire(event: &str, payload: Json) {
	LISTENERS.lock().unwrap().retain(|(name, tx)| *name != event || tx.unbounded_send(Value::from_json(payload.clone())).is_ok());
}

pub struct Channel;

impl ServerChannel for Channel {
	fn call(&self, _ctx: &str, command: &str, arg: Value) -> BoxFuture<'static, Result<Value, CallError>> {
		let arg = arg.into_json();
		let result = match command {
			"close" | "reload" | "terminate" => {
				fire(command, json!({ "sessionId": arg[0] }));
				Ok(Value::Undefined)
			}
			"attach" => {
				fire(command, json!({ "sessionId": arg[0], "port": arg[1], "subId": arg[2] }));
				Ok(Value::Undefined)
			}
			// shortcut: upstream opens an extension development window and a CDP bridge to the renderer;
			// neither is ported, so report upstream's own failure shape. Port with debugging support.
			"openExtensionDevelopmentHostWindow" | "attachToCurrentWindowRenderer" => Ok(Value::from_json(json!({ "success": false }))),
			_ => Err(CallError::message("Method not implemented.")),
		};
		ready(result).boxed()
	}

	fn listen(&self, _ctx: &str, event: &str, _arg: Value) -> Result<EventStream, CallError> {
		let name = EVENTS.iter().find(|e| **e == event).ok_or_else(|| CallError::message("Method not implemented."))?;
		let (tx, rx) = unbounded();
		let mut listeners = LISTENERS.lock().unwrap();
		// Drop listeners whose stream is gone; `fire` only prunes the ones of the event it fires.
		listeners.retain(|(_, tx)| !tx.is_closed());
		listeners.push((name, tx));
		Ok(rx.boxed())
	}
}

#[cfg(test)]
mod tests {
	use super::*;

	#[test]
	fn relays_to_listeners_of_that_event_only() {
		let mut reload = Channel.listen("", "reload", Value::Undefined).unwrap();
		let mut close = Channel.listen("", "close", Value::Undefined).unwrap();
		futures::executor::block_on(Channel.call("", "reload", Value::from_json(json!(["s1"])))).unwrap();
		let got = futures::executor::block_on(reload.next()).unwrap().into_json();
		assert_eq!(got, json!({ "sessionId": "s1" }));
		assert!(close.next().now_or_never().is_none());
		assert!(Channel.listen("", "bogus", Value::Undefined).is_err());
		assert!(futures::executor::block_on(Channel.call("", "bogus", Value::Undefined)).is_err());
	}
}
