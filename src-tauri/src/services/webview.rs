//! `webview` channel. Port of `WebviewMainService` (`platform/webview/common/webviewManagerService.ts`).
//! The workbench calls `setIgnoreMenuShortcuts` on every webview focus/blur, so the channel must exist.

use futures::future::{BoxFuture, FutureExt, ready};
use futures::stream::StreamExt;
use vscode_ipc::{CallError, EventStream, ServerChannel, Value};

pub struct Channel;

impl Channel {
	fn handle(command: &str) -> Result<Value, CallError> {
		match command {
			// shortcut: find-in-webview and menu-shortcut suppression unsupported, port with WKWebView find API when needed (W67)
			"setIgnoreMenuShortcuts" | "findInFrame" | "stopFindInFrame" => Ok(Value::Undefined),
			_ => Err(CallError::message(format!("Call not found: {command}"))),
		}
	}
}

impl ServerChannel for Channel {
	fn call(&self, _ctx: &str, command: &str, _arg: Value) -> BoxFuture<'static, Result<Value, CallError>> {
		ready(Self::handle(command)).boxed()
	}

	fn listen(&self, _ctx: &str, event: &str, _arg: Value) -> Result<EventStream, CallError> {
		match event {
			"onFoundInFrame" => Ok(futures::stream::pending().boxed()),
			_ => Err(CallError::message(format!("Event not found: {event}"))),
		}
	}
}

#[cfg(test)]
mod tests {
	use super::*;

	#[test]
	fn commands_return_null() {
		for c in ["setIgnoreMenuShortcuts", "findInFrame", "stopFindInFrame"] {
			assert!(matches!(Channel::handle(c), Ok(Value::Undefined)), "{c}");
		}
		assert!(Channel::handle("nope").is_err());
	}
}
