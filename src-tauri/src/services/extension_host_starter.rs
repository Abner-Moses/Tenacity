//! `extensionHostStarter` channel. Port of `ExtensionHostStarter`
//! (`platform/extensions/electron-main/extensionHostStarter.ts`), 4.2a: spawn Node, forward
//! stdout/stderr/exit, kill. No message protocol yet (4.2b, after 4.1), so `onDynamicMessage`
//! never fires.

use std::collections::HashMap;
use std::io::Read;
use std::os::unix::process::ExitStatusExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use futures::channel::mpsc::{UnboundedSender, unbounded};
use futures::future::{BoxFuture, FutureExt, ready};
use futures::stream::StreamExt;
use serde_json::json;
use vscode_ipc::{CallError, EventStream, ServerChannel, Value};

const EVENTS: [&str; 4] = ["onDynamicStdout", "onDynamicStderr", "onDynamicMessage", "onDynamicExit"];

/// shortcut: dev Node path; packaging bundles Node 24 (ROADMAP 8.1). `TENACITY_NODE` overrides it.
fn node_path() -> PathBuf {
	std::env::var_os("TENACITY_NODE").map(PathBuf::from).unwrap_or_else(|| "/opt/homebrew/opt/node@24/bin/node".into())
}

/// Event subscribers by (event, extension host id).
#[derive(Default)]
struct Listeners(Mutex<HashMap<(&'static str, String), Vec<UnboundedSender<Value>>>>);

impl Listeners {
	fn emit(&self, event: &'static str, id: &str, value: Value) {
		if let Some(senders) = self.0.lock().unwrap().get_mut(&(event, id.to_string())) {
			senders.retain(|s| s.unbounded_send(value.clone()).is_ok());
		}
	}
}

struct Host {
	pid: u32,
	exited: Arc<AtomicBool>,
}

#[derive(Default)]
struct Inner {
	listeners: Arc<Listeners>,
	hosts: Mutex<HashMap<String, Host>>,
	last_id: AtomicU32,
}

impl Inner {
	/// Spawns `node args` for host `id`; output and exit become events. Returns the pid.
	fn spawn(&self, id: &str, node: &Path, args: &[String], env: &[(String, String)]) -> std::io::Result<u32> {
		let mut child = Command::new(node)
			.args(args)
			.envs(env.iter().cloned())
			.stdin(Stdio::null())
			.stdout(Stdio::piped())
			.stderr(Stdio::piped())
			.spawn()?;
		let pid = child.id();
		let exited = Arc::new(AtomicBool::new(false));
		self.hosts.lock().unwrap().insert(id.to_string(), Host { pid, exited: exited.clone() });

		let pump = |mut pipe: Box<dyn Read + Send>, event: &'static str| {
			let (listeners, id) = (self.listeners.clone(), id.to_string());
			std::thread::spawn(move || {
				let mut buf = [0u8; 8192];
				// shortcut: a multi-byte character split across reads becomes U+FFFD (upstream decodes per chunk too).
				while let Ok(n) = pipe.read(&mut buf) {
					if n == 0 {
						break;
					}
					listeners.emit(event, &id, Value::String(String::from_utf8_lossy(&buf[..n]).into_owned()));
				}
			})
		};
		let out = pump(Box::new(child.stdout.take().unwrap()), "onDynamicStdout");
		let err = pump(Box::new(child.stderr.take().unwrap()), "onDynamicStderr");
		let (listeners, id) = (self.listeners.clone(), id.to_string());
		std::thread::spawn(move || {
			let status = child.wait();
			// Deliver all output before the exit.
			let _ = (out.join(), err.join());
			exited.store(true, Ordering::SeqCst);
			let (code, signal) = match status {
				Ok(s) => (s.code(), s.signal().map(signal_name)),
				Err(_) => (None, None),
			};
			listeners.emit("onDynamicExit", &id, Value::Object(json!({ "code": code, "signal": signal })));
		});
		Ok(pid)
	}

	fn host(&self, id: &str) -> Result<(u32, Arc<AtomicBool>), CallError> {
		let hosts = self.hosts.lock().unwrap();
		let host = hosts.get(id).ok_or_else(|| CallError::message("Unknown extension host!"))?;
		Ok((host.pid, host.exited.clone()))
	}

	fn kill(&self, id: &str) -> Result<(), CallError> {
		let (pid, exited) = self.host(id)?;
		if !exited.load(Ordering::SeqCst) {
			unsafe { libc::kill(pid as i32, libc::SIGTERM) };
		}
		Ok(())
	}
}

fn signal_name(s: i32) -> &'static str {
	match s {
		libc::SIGKILL => "SIGKILL",
		libc::SIGTERM => "SIGTERM",
		libc::SIGINT => "SIGINT",
		libc::SIGABRT => "SIGABRT",
		libc::SIGSEGV => "SIGSEGV",
		libc::SIGHUP => "SIGHUP",
		_ => "SIGUNKNOWN",
	}
}

// Upstream `dispose` does not kill hosts, but quitting the app must not orphan them.
// shortcut: this runs only if the channel is dropped; a hard process exit leaves hosts running
// (4.2b: they exit when their socket closes). Kill from `lifecycle` at quit if that proves false.
impl Drop for Inner {
	fn drop(&mut self) {
		for host in self.hosts.lock().unwrap().values() {
			if !host.exited.load(Ordering::SeqCst) {
				unsafe { libc::kill(host.pid as i32, libc::SIGTERM) };
			}
		}
	}
}

pub struct Channel {
	app_root: PathBuf,
	inner: Arc<Inner>,
}

impl Channel {
	pub fn new(app_root: PathBuf) -> Self {
		Self { app_root, inner: Arc::default() }
	}

	fn start(&self, id: &str, opts: &serde_json::Value) -> Result<Value, CallError> {
		if self.inner.host(id).is_ok() {
			return Err(CallError::message("Extension host already started"));
		}
		let mut env: Vec<(String, String)> = std::env::vars().collect();
		env.extend(opts["env"].as_object().into_iter().flatten().filter_map(|(k, v)| Some((k.clone(), v.as_str()?.to_string()))));
		env.push(("VSCODE_ESM_ENTRYPOINT".into(), "vs/workbench/api/node/extensionHostProcess".into()));
		env.push(("VSCODE_HANDLES_UNCAUGHT_ERRORS".into(), "true".into()));
		let mut args: Vec<String> = opts["execArgv"].as_array().into_iter().flatten().filter_map(|v| v.as_str().map(String::from)).collect();
		args.extend([
			self.app_root.join("out/bootstrap-fork.js").to_string_lossy().into_owned(),
			"--type=extensionHost".into(),
			"--skipWorkspaceStorageLock".into(),
		]);
		let pid = self.inner.spawn(id, &node_path(), &args, &env).map_err(|e| CallError::message(format!("Cannot start extension host: {e}")))?;
		Ok(Value::Object(json!({ "pid": pid })))
	}
}

impl ServerChannel for Channel {
	fn call(&self, _ctx: &str, command: &str, arg: Value) -> BoxFuture<'static, Result<Value, CallError>> {
		let arg = arg.into_json();
		let id = arg[0].as_str().unwrap_or_default().to_string();
		let result = match command {
			"createExtensionHost" => {
				let id = (self.inner.last_id.fetch_add(1, Ordering::SeqCst) + 1).to_string();
				Ok(Value::Object(json!({ "id": id })))
			}
			"start" => self.start(&id, &arg[1]),
			// shortcut: no inspect port (ROADMAP 4.2); like a host started without one.
			"enableInspectPort" => Ok(Value::Object(json!(false))),
			"kill" => self.inner.kill(&id).map(|()| Value::Undefined),
			"waitForExit" => {
				let waited = self.inner.host(&id);
				let max = arg[1].as_u64().unwrap_or(0);
				return async move {
					let (_, exited) = waited?;
					let mut left = max;
					while !exited.load(Ordering::SeqCst) && left > 0 {
						tokio::time::sleep(Duration::from_millis(20)).await;
						left = left.saturating_sub(20);
					}
					Ok(Value::Undefined)
				}
				.boxed();
			}
			_ => Err(CallError::message(format!("Call not found: {command}"))),
		};
		ready(result).boxed()
	}

	fn listen(&self, _ctx: &str, event: &str, arg: Value) -> Result<EventStream, CallError> {
		let event = EVENTS.iter().find(|e| **e == event).ok_or_else(|| CallError::message(format!("Unknown event: {event}")))?;
		// The event argument is the extension host id itself.
		let id = arg.into_json().as_str().unwrap_or_default().to_string();
		let (tx, rx) = unbounded();
		self.inner.listeners.0.lock().unwrap().entry((event, id)).or_default().push(tx);
		Ok(rx.boxed())
	}
}

#[cfg(test)]
mod tests {
	use super::*;

	async fn next(rx: &mut EventStream) -> Value {
		tokio::time::timeout(Duration::from_secs(10), rx.next()).await.unwrap().unwrap()
	}

	fn subscribe(inner: &Inner, event: &'static str, id: &str) -> futures::channel::mpsc::UnboundedReceiver<Value> {
		let (tx, rx) = unbounded();
		inner.listeners.0.lock().unwrap().entry((event, id.into())).or_default().push(tx);
		rx
	}

	fn run(inner: &Inner, id: &str, script: &str) -> u32 {
		inner.spawn(id, &node_path(), &["-e".into(), script.into()], &[]).unwrap()
	}

	#[tokio::test]
	async fn forwards_stdout_and_exit_code() {
		let inner = Inner::default();
		let mut out = subscribe(&inner, "onDynamicStdout", "1");
		let mut exit = subscribe(&inner, "onDynamicExit", "1");
		run(&inner, "1", "console.log('hi'); process.exit(3)");
		assert_eq!(out.next().await, Some(Value::String("hi\n".into())));
		assert_eq!(exit.next().await, Some(Value::Object(json!({ "code": 3, "signal": null }))));
	}

	#[tokio::test]
	async fn kill_ends_a_running_child() {
		let inner = Inner::default();
		let mut exit = subscribe(&inner, "onDynamicExit", "1");
		run(&inner, "1", "setInterval(() => {}, 1000)");
		inner.kill("1").unwrap();
		assert_eq!(exit.next().await, Some(Value::Object(json!({ "code": null, "signal": "SIGTERM" }))));
		assert!(inner.kill("nope").is_err());
	}

	#[tokio::test]
	async fn channel_commands() {
		let channel = Channel::new(PathBuf::new());
		let id = channel.call("", "createExtensionHost", Value::Array(vec![])).await.unwrap().into_json()["id"].clone();
		assert_eq!(id, "1");
		let mut exit = channel.listen("", "onDynamicExit", Value::String("1".into())).unwrap();
		// A bad entry point makes node exit non-zero; `start` still answers with a pid.
		let started = channel.call("", "start", Value::Array(vec![Value::String("1".into()), Value::Object(json!({ "env": {} }))])).await.unwrap();
		assert!(started.into_json()["pid"].as_u64().unwrap() > 0);
		channel.call("", "waitForExit", Value::Array(vec![Value::String("1".into()), Value::Int(10_000)])).await.unwrap();
		assert_ne!(next(&mut exit).await.into_json()["code"], 0);
	}
}
