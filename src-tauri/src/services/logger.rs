//! `logger` channel. Port of `LoggerChannel` (`platform/log/electron-main/logIpc.ts`): the window's
//! `LoggerChannelClient` creates loggers for files under its logs folder and sends it lines.

use std::collections::HashMap;
use std::fs::File;
use std::io::Write;
use std::path::PathBuf;
use std::sync::Mutex;

use futures::future::{BoxFuture, FutureExt, ready};
use futures::stream::StreamExt;
use vscode_ipc::{CallError, EventStream, ServerChannel, Value};

use super::file_path;

#[derive(Default)]
pub struct Channel {
	loggers: Mutex<HashMap<PathBuf, File>>,
}

impl Channel {
	fn handle(&self, command: &str, arg: serde_json::Value) -> Result<(), CallError> {
		match command {
			"createLogger" => {
				let path = file_path(&arg[0])?;
				let open = || {
					std::fs::create_dir_all(path.parent()?).ok()?;
					File::options().create(true).append(true).open(&path).ok()
				};
				let file = open().ok_or_else(|| CallError::message(format!("Cannot open log file {}", path.display())))?;
				self.loggers.lock().unwrap().insert(path, file);
			}
			"log" => {
				let path = file_path(&arg[0])?;
				// Like upstream: a logger may be gone while messages are still in flight.
				let mut loggers = self.loggers.lock().unwrap();
				let Some(file) = loggers.get_mut(&path) else { return Ok(()) };
				// shortcut: the client already filters by level, so main writes every line it gets
				// (upstream filters again); revisit if main-side log levels ever diverge.
				let mut out = String::new();
				for entry in arg[1].as_array().into_iter().flatten() {
					out.push_str(&format_line(entry[0].as_i64().unwrap_or(3), entry[1].as_str().unwrap_or_default()));
				}
				let _ = file.write_all(out.as_bytes());
			}
			"consoleLog" => eprintln!("{}", arg[1]),
			// shortcut: upstream keeps a logger registry in main that shares log level and visibility
			// changes between windows; without it a change applies only to the window that made it. Port it if that matters.
			"setLogLevel" | "setVisibility" | "registerLogger" | "deregisterLogger" => {}
			_ => return Err(CallError::message(format!("Call not found: {command}"))),
		}
		Ok(())
	}
}

/// spdlog's pattern `%Y-%m-%d %H:%M:%S.%e [%l] %v` (`platform/log/node/spdlogLog.ts`).
fn format_line(level: i64, message: &str) -> String {
	let level = match level {
		1 => "trace",
		2 => "debug",
		3 => "info",
		4 => "warning",
		_ => "error",
	};
	format!("{} [{level}] {message}\n", chrono::Local::now().format("%Y-%m-%d %H:%M:%S%.3f"))
}

impl ServerChannel for Channel {
	fn call(&self, _ctx: &str, command: &str, arg: Value) -> BoxFuture<'static, Result<Value, CallError>> {
		ready(self.handle(command, arg.into_json()).map(|()| Value::Undefined)).boxed()
	}

	fn listen(&self, _ctx: &str, event: &str, _arg: Value) -> Result<EventStream, CallError> {
		match event {
			// Never fire: nothing in main changes log levels, visibility or loggers yet (see above).
			"onDidChangeLoggers" | "onDidChangeLogLevel" | "onDidChangeVisibility" => Ok(futures::stream::pending().boxed()),
			_ => Err(CallError::message(format!("Event not found: {event}"))),
		}
	}
}

#[cfg(test)]
mod tests {
	use super::*;
	use serde_json::json;

	#[test]
	fn writes_lines_after_create_logger() {
		let dir = std::env::temp_dir().join(format!("tenacity-logger-{}", uuid::Uuid::new_v4()));
		let path = dir.join("window1/renderer.log");
		let uri = json!({ "scheme": "file", "path": path });
		let channel = Channel::default();
		// Before createLogger: dropped, like upstream.
		channel.handle("log", json!([uri, [[3, "early"]]])).unwrap();
		channel.handle("createLogger", json!([uri, {}, 1])).unwrap();
		channel.handle("log", json!([uri, [[3, "hello"], [4, "careful"]]])).unwrap();
		let text = std::fs::read_to_string(&path).unwrap();
		let lines: Vec<_> = text.lines().collect();
		assert_eq!(lines.len(), 2);
		// `2024-01-02 03:04:05.678 [info] hello`
		assert_eq!(lines[0].len(), "2024-01-02 03:04:05.678 [info] hello".len());
		assert!(lines[0].ends_with(" [info] hello") && lines[1].ends_with(" [warning] careful"));
		assert!(channel.handle("nope", json!([])).is_err());
		std::fs::remove_dir_all(dir).unwrap();
	}
}
