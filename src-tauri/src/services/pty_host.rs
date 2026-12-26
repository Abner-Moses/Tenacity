//! The pty host: upstream's `ptyHostMain`, run under plain Node as a child process. It gets a parent port and one
//! message port, both Unix sockets (message_port.rs), and serves its `ptyHost` channel on the port.
//!
//! `Channel` is the renderer's `localPty` channel (upstream: `PtyHostService`). It forwards calls and events to the
//! host, and starts and restarts it.

use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::{Arc, Mutex, mpsc};
use std::time::Duration;

use futures::channel::mpsc as fmpsc;
use futures::future::{BoxFuture, FutureExt};
use futures::stream::StreamExt;
use vscode_ipc::{CallError, ChannelClient, EventStream, Response, ServerChannel, Value};

use super::message_port::{self, PARENT_PORT_ENV, port_message};
use super::node::{Process, node_path, spawn_host};

const PTY_HOST: &str = "ptyHost";
/// Upstream's `Constants.MaxRestarts`.
const MAX_RESTARTS: u32 = 5;

/// `out/bootstrap-fork.js --type=ptyHost` under Node, as `nodePtyHostStarter.ts` does.
fn command(app_root: &Path) -> Command {
	let mut cmd = Command::new(node_path());
	cmd.arg(app_root.join("out/bootstrap-fork.js"))
		.arg("--type=ptyHost")
		// shortcut: logs go to a temp folder until the window's logsHome is plumbed through.
		.arg("--logsPath")
		.arg(std::env::temp_dir().join("tenacity-ptyhost-logs"))
		.env("VSCODE_ESM_ENTRYPOINT", "vs/platform/terminal/node/ptyHostMain")
		.env("VSCODE_VERBOSE_LOGGING", "true")
		// shortcut: upstream defaults (3 h grace, 5 min short grace, 100 lines); upstream passes the
		// per-setting values, which the Rust side does not read yet.
		.env("VSCODE_RECONNECT_GRACE_TIME", "10800000")
		.env("VSCODE_RECONNECT_SHORT_GRACE_TIME", "300000")
		.env("VSCODE_RECONNECT_SCROLLBACK", "100");
	cmd
}

/// A running pty host.
struct Host {
	client: Arc<ChannelClient>,
	process: Process,
	/// Its exit is known: use a new host.
	dead: AtomicBool,
	/// Replaced by `restartPtyHost`: its exit is not a crash.
	retired: AtomicBool,
}

impl Host {
	/// `on_exit` runs once the child is gone and reaped, with its exit code.
	fn start(mut cmd: Command, user_data: &Path, on_exit: impl FnOnce(&Arc<Host>, i32) + Send + 'static) -> std::io::Result<Arc<Host>> {
		// The host never posts to its parent port, so nobody reads it.
		let (parent, _) = message_port::open(user_data)?;
		let (port, frames) = message_port::open(user_data)?;
		parent.send(port_message(serde_json::Value::Null, &port))?;
		// An IPC client sends its context first.
		let mut ctx = Vec::new();
		Value::String("main".into()).encode(&mut ctx);
		port.send(ctx)?;
		let child = spawn_host(cmd.env(PARENT_PORT_ENV, parent.path()), PTY_HOST)?;

		let port = Arc::new(port);
		let sink = port.clone();
		let client = ChannelClient::new(move |bytes| {
			let _ = sink.send(bytes);
		});
		let host = Arc::new(Host { client: client.clone(), process: Process::new(&child), dead: AtomicBool::new(false), retired: AtomicBool::new(false) });
		let (reading, drained) = mpsc::channel::<()>();
		std::thread::spawn(move || {
			let _reading = reading;
			for frame in frames {
				match Response::decode(&frame) {
					// Must not block: this thread reads all terminal output.
					Ok(response) => client.handle(response),
					Err(e) => eprintln!("[ptyHost] bad frame: {e:?}"),
				}
			}
		});
		let exiting = host.clone();
		std::thread::spawn(move || {
			let code = exiting.process.wait(child).ok().and_then(|s| s.code()).unwrap_or(-1);
			// Deliver what the host sent last. A host that died before it connected never ends the frames: close the port.
			let _ = drained.recv_timeout(Duration::from_secs(1));
			port.close();
			drop(parent);
			exiting.dead.store(true, Ordering::SeqCst);
			exiting.client.close();
			on_exit(&exiting, code);
		});
		Ok(host)
	}
}

type Listeners = Mutex<Vec<fmpsc::UnboundedSender<Value>>>;

fn fire(listeners: &Listeners, data: Value) {
	listeners.lock().unwrap().retain(|tx| tx.unbounded_send(data.clone()).is_ok());
}

struct Shared {
	command: Box<dyn Fn() -> Command + Send + Sync>,
	user_data: PathBuf,
	host: Mutex<Option<Arc<Host>>>,
	restarts: AtomicU32,
	on_start: Listeners,
	on_exit: Listeners,
}

impl Shared {
	fn start(self: &Arc<Self>) -> Result<Arc<Host>, CallError> {
		let shared = self.clone();
		Host::start((self.command)(), &self.user_data, move |dead, code| shared.host_exited(dead, code)).map_err(|e| CallError::message(format!("Could not start the pty host: {e}")))
	}

	/// Upstream's `onDidProcessExit` handler: tell listeners, then start a new host, at most
	/// `MAX_RESTARTS + 1` times (upstream checks `_restartCount <= MaxRestarts` before counting).
	fn host_exited(self: &Arc<Self>, dead: &Arc<Host>, code: i32) {
		// `restartPtyHost` sets `retired` under the slot lock, so checking under it too means a restart
		// either already owns the replacement and its start event, or has not begun.
		let mut slot = self.host.lock().unwrap();
		if dead.retired.load(Ordering::SeqCst) {
			return;
		}
		fire(&self.on_exit, Value::Int(code));
		if self.restarts.fetch_add(1, Ordering::Relaxed) > MAX_RESTARTS {
			return eprintln!("[ptyHost] terminated unexpectedly with code {code}, giving up");
		}
		// A call may already have started the replacement; listeners still need onPtyHostStart, after the exit.
		if slot.as_ref().is_some_and(|h| Arc::ptr_eq(h, dead)) {
			match self.start() {
				Ok(host) => *slot = Some(host),
				Err(e) => return eprintln!("[ptyHost] restart failed: {e:?}"),
			}
		}
		drop(slot);
		fire(&self.on_start, Value::Undefined);
	}
}

/// The renderer's `localPty` channel. One pty host per app, started by the first call that needs it.
pub struct Channel {
	shared: Arc<Shared>,
}

impl Channel {
	pub fn new(app_root: PathBuf, user_data: PathBuf) -> Self {
		Self::with_command(user_data, Box::new(move || command(&app_root)))
	}

	fn with_command(user_data: PathBuf, command: Box<dyn Fn() -> Command + Send + Sync>) -> Self {
		Channel { shared: Arc::new(Shared { command, user_data, host: Mutex::new(None), restarts: AtomicU32::new(0), on_start: Mutex::default(), on_exit: Mutex::default() }) }
	}

	fn host(&self) -> Result<Arc<Host>, CallError> {
		let mut slot = self.shared.host.lock().unwrap();
		if let Some(host) = slot.as_ref() {
			if !host.dead.load(Ordering::SeqCst) {
				return Ok(host.clone());
			}
			if self.shared.restarts.load(Ordering::Relaxed) > MAX_RESTARTS {
				return Err(CallError::message("The pty host kept crashing and was not restarted"));
			}
		}
		let host = self.shared.start()?;
		*slot = Some(host.clone());
		Ok(host)
	}
}

impl ServerChannel for Channel {
	fn call(&self, _ctx: &str, command: &str, arg: Value) -> BoxFuture<'static, Result<Value, CallError>> {
		if command == "restartPtyHost" {
			// Upstream `restartPtyHost`: dispose and start, no exit event, not counted as a crash.
			let mut slot = self.shared.host.lock().unwrap();
			let old = slot.take();
			if let Some(old) = &old {
				old.retired.store(true, Ordering::SeqCst);
			}
			let started = self.shared.start().map(|host| *slot = Some(host));
			drop(slot);
			if started.is_ok() {
				fire(&self.shared.on_start, Value::Undefined);
			}
			return async move {
				// Upstream `_disposePtyHost`: `shutdownAll` first so the old host ends its shells instead of orphaning them.
				// shortcut: bounded 2 s wait, then SIGKILL; upstream fires and forgets.
				if let Some(old) = old {
					let _ = tokio::time::timeout(Duration::from_secs(2), old.client.call(PTY_HOST, "shutdownAll", Value::Undefined)).await;
					old.process.signal(libc::SIGKILL);
				}
				started.map(|_| Value::Undefined)
			}
			.boxed();
		}
		match self.host() {
			Ok(host) => host.client.call(PTY_HOST, command, arg),
			Err(e) => futures::future::ready(Err(e)).boxed(),
		}
	}

	fn listen(&self, _ctx: &str, event: &str, arg: Value) -> Result<EventStream, CallError> {
		let listeners = match event {
			"onPtyHostStart" => &self.shared.on_start,
			"onPtyHostExit" => &self.shared.on_exit,
			// shortcut: no heartbeat channel, the unresponsive notice never shows; port it if hung hosts are seen
			"onPtyHostUnresponsive" | "onPtyHostResponsive" => return Ok(futures::stream::pending().boxed()),
			_ => return self.host()?.client.listen(PTY_HOST, event, arg),
		};
		let (tx, rx) = fmpsc::unbounded();
		listeners.lock().unwrap().push(tx);
		Ok(rx.boxed())
	}
}

#[cfg(test)]
mod tests {
	use super::*;

	const T: Duration = Duration::from_secs(20);

	/// Node running `script`, where `serve(onRequest)` connects like the real host: it reads the port's path from the
	/// parent port, sends `Initialize` after the context string, then calls `onRequest(reply)` per request.
	fn fake(script: &str) -> Command {
		let prelude = r#"
			const net = require('net');
			const frames = (path, on) => { let b = Buffer.alloc(0); const s = net.connect(path); s.on('data', d => {
				b = Buffer.concat([b, d]);
				while (b.length >= 4 && b.length >= 4 + b.readUInt32BE(0)) { const n = 4 + b.readUInt32BE(0); on(b.subarray(4, n)); b = b.subarray(n); }
			}); return s; };
			const serve = onRequest => frames(process.env.VSCODE_TENACITY_PARENT_PORT, m => {
				const send = hex => { const p = Buffer.from(hex, 'hex'), h = Buffer.alloc(4); h.writeUInt32BE(p.length); port.write(Buffer.concat([h, p])); };
				let first = true;
				const port = frames(JSON.parse(m).ports[0], () => { if (first) { first = false; send('INIT'); } else { onRequest(send); } });
			});"#;
		let mut cmd = Command::new(node_path());
		cmd.arg("-e").arg(prelude.replace("INIT", &hex(Response::Initialize)) + script);
		cmd
	}

	fn hex(response: Response) -> String {
		response.encode().iter().map(|b| format!("{b:02x}")).collect()
	}

	/// The answer to the host's first call.
	fn zsh() -> String {
		hex(Response::PromiseSuccess { id: 1, data: Value::String("zsh".into()) })
	}

	fn channel(name: &str, script: String) -> Channel {
		Channel::with_command(std::env::temp_dir().join(format!("tn-pty-{name}-{}", std::process::id())), Box::new(move || fake(&script)))
	}

	/// Ends a host for good: no restart, no process left behind.
	fn stop(host: &Host) {
		host.retired.store(true, Ordering::SeqCst);
		host.process.signal(libc::SIGKILL);
	}

	/// Answers the first request with a canned success for id 1 and the second with an event for listener id 2.
	#[tokio::test]
	async fn calls_and_events_reach_the_host() {
		let fire = hex(Response::EventFire { id: 2, data: Value::Int(7) });
		let channel = channel("bridge", format!("let n = 0; serve(send => send(++n === 1 ? '{}' : '{fire}'));", zsh()));
		let call = channel.call("", "getDefaultSystemShell", Value::Undefined);
		let mut events = channel.listen("", "onProcessData", Value::Undefined).unwrap();
		assert_eq!(tokio::time::timeout(T, call).await.unwrap(), Ok(Value::String("zsh".into())));
		assert_eq!(tokio::time::timeout(T, events.next()).await.unwrap(), Some(Value::Int(7)));
		stop(&channel.host().unwrap());
	}

	/// Waits until the host has exited and is marked dead.
	async fn until_dead(host: &Host) {
		tokio::time::timeout(T, async {
			while !host.dead.load(Ordering::SeqCst) {
				tokio::time::sleep(Duration::from_millis(20)).await;
			}
		})
		.await
		.unwrap();
	}

	/// After six crashes (upstream's count) a dead host is not replaced. This host dies before it connects.
	#[tokio::test]
	async fn restarts_are_capped() {
		let channel = channel("cap", String::new());
		let dead = Host::start(fake(""), &channel.shared.user_data, |_, _| {}).unwrap();
		until_dead(&dead).await;
		*channel.shared.host.lock().unwrap() = Some(dead);
		channel.shared.restarts.store(MAX_RESTARTS + 1, Ordering::Relaxed);
		let err = channel.call("", "getDefaultSystemShell", Value::Undefined).await.unwrap_err();
		assert!(format!("{err:?}").contains("kept crashing"), "{err:?}");
	}

	/// A requested restart starts a new host and fires onPtyHostStart, but is no crash: no
	/// onPtyHostExit and no count.
	#[tokio::test]
	async fn manual_restart_is_not_a_crash() {
		let channel = channel("manual", "setInterval(() => {}, 1000)".into());
		let mut exit = channel.listen("", "onPtyHostExit", Value::Undefined).unwrap();
		let mut start = channel.listen("", "onPtyHostStart", Value::Undefined).unwrap();
		let first = channel.host().unwrap();
		channel.call("", "restartPtyHost", Value::Undefined).await.unwrap();
		assert_eq!(start.next().await, Some(Value::Undefined));
		until_dead(&first).await;
		assert!(tokio::time::timeout(Duration::from_millis(500), exit.next()).await.is_err());
		assert_eq!(channel.shared.restarts.load(Ordering::Relaxed), 0);
		let second = channel.host().unwrap();
		assert!(!Arc::ptr_eq(&first, &second));
		stop(&second);
	}

	/// The first child exits with code 3 without answering; the second answers.
	#[tokio::test]
	async fn a_crashed_host_is_restarted() {
		let marker = std::env::temp_dir().join(format!("tenacity-pty-test-{}", std::process::id()));
		let _ = std::fs::remove_file(&marker);
		let script = format!(
			"const fs = require('fs'), m = {:?}; if (!fs.existsSync(m)) {{ fs.writeFileSync(m, '1'); setTimeout(() => process.exit(3), 200); }} else {{ serve(send => send('{}')); }}",
			marker.to_string_lossy(),
			zsh()
		);
		let channel = channel("crash", script);
		let mut exit = channel.listen("", "onPtyHostExit", Value::Undefined).unwrap();
		let mut start = channel.listen("", "onPtyHostStart", Value::Undefined).unwrap();
		let first = channel.call("", "getDefaultSystemShell", Value::Undefined);
		assert!(first.await.is_err());
		assert_eq!(tokio::time::timeout(T, exit.next()).await.unwrap(), Some(Value::Int(3)));
		assert_eq!(tokio::time::timeout(T, start.next()).await.unwrap(), Some(Value::Undefined));
		let second = channel.call("", "getDefaultSystemShell", Value::Undefined);
		assert_eq!(tokio::time::timeout(T, second).await.unwrap(), Ok(Value::String("zsh".into())));
		stop(&channel.host().unwrap());
		let _ = std::fs::remove_file(&marker);
	}
}
