//! The pty host: upstream's `ptyHostMain` run under plain Node as a child process
//! (`nodePtyHostStarter.ts`, `ChildProcessServer` over `process.send`). Rust owns the child and
//! speaks Node's IPC to it: newline-delimited JSON on fd 3 (`NODE_CHANNEL_FD=3`,
//! `NODE_CHANNEL_SERIALIZATION_MODE=json`), which is what `child_process.fork` sets up.
//!
//! `Channel` is the renderer's `localPty` channel (upstream: `PtyHostService` in the shared
//! process). It forwards calls and events to the host's `ptyHost` channel. Each message is one
//! `ChannelServer`/`ChannelClient` frame (crates/vscode-ipc), base64-encoded as a JSON string,
//! exactly what `ipc.cp.ts` `Server` sends with `process.send`.

use std::io::{BufRead, BufReader, Read, Write};
use std::os::fd::AsRawFd;
use std::os::unix::net::UnixStream;
use std::os::unix::process::CommandExt;
use std::path::Path;
use std::process::{Child, Command, Stdio};
use std::collections::HashMap;
use std::path::PathBuf;
use std::pin::Pin;
use std::sync::atomic::{AtomicI32, AtomicU32, Ordering};
use std::sync::mpsc::{self, Receiver};
use std::sync::{Arc, Mutex};
use std::task::{Context, Poll};

use base64::Engine as _;
use base64::engine::general_purpose::STANDARD;
use futures::channel::{mpsc as fmpsc, oneshot};
use futures::future::{BoxFuture, FutureExt};
use futures::stream::{Stream, StreamExt};
use serde_json::Value;
use vscode_ipc::{CallError, EventStream, Request, Response, ServerChannel, Value as Ipc};

use super::node::{DANGEROUS_ENV, node_path};

pub struct PtyHost {
	child: Child,
	/// Queue for the writer thread: a full socket buffer must not block the caller (the main thread).
	writer: mpsc::Sender<Vec<u8>>,
	/// Messages the child sent with `process.send`. Take it once with `receiver.take()`.
	pub receiver: Option<Receiver<Value>>,
}

impl PtyHost {
	/// Send one message (the child's `process.on('message')` receives it).
	pub fn send(&self, message: &Value) -> std::io::Result<()> {
		let mut line = serde_json::to_vec(message)?;
		line.push(b'\n');
		self.writer.send(line).map_err(|_| std::io::ErrorKind::BrokenPipe.into())
	}
}

impl Drop for PtyHost {
	fn drop(&mut self) {
		let _ = self.child.kill();
		let _ = self.child.wait();
	}
}

/// Run `out/bootstrap-fork.js --type=ptyHost` under Node, as `nodePtyHostStarter.ts` does.
pub fn spawn(app_root: &Path) -> std::io::Result<PtyHost> {
	// shortcut: logs go to a temp folder until the window's logsHome is plumbed through.
	let logs = std::env::temp_dir().join("tenacity-ptyhost-logs");
	let script = app_root.join("out/bootstrap-fork.js");
	let args = [
		script.to_string_lossy().into_owned(),
		"--type=ptyHost".into(),
		"--logsPath".into(),
		logs.to_string_lossy().into_owned(),
	];
	// shortcut: upstream defaults (3 h grace, 5 min short grace, 100 lines); upstream passes the
	// per-setting values, which the Rust side does not read yet.
	let env = [
		("VSCODE_ESM_ENTRYPOINT", "vs/platform/terminal/node/ptyHostMain"),
		("VSCODE_PIPE_LOGGING", "true"),
		("VSCODE_VERBOSE_LOGGING", "true"),
		("VSCODE_RECONNECT_GRACE_TIME", "10800000"),
		("VSCODE_RECONNECT_SHORT_GRACE_TIME", "300000"),
		("VSCODE_RECONNECT_SCROLLBACK", "100"),
	];
	spawn_node(&args, &env)
}

fn forward(name: &'static str, pipe: impl Read + Send + 'static) {
	std::thread::spawn(move || {
		for line in BufReader::new(pipe).lines().map_while(Result::ok) {
			eprintln!("[ptyHost] {name}: {line}");
		}
	});
}

fn spawn_node(args: &[String], env: &[(&str, &str)]) -> std::io::Result<PtyHost> {
	let (parent, child_end) = UnixStream::pair()?;
	let child_fd = child_end.as_raw_fd();
	let mut cmd = Command::new(node_path());
	cmd.args(args)
		.envs(env.iter().copied())
		.env("VSCODE_PARENT_PID", std::process::id().to_string())
		.env("NODE_CHANNEL_FD", "3")
		.env("NODE_CHANNEL_SERIALIZATION_MODE", "json")
		.stdin(Stdio::null())
		.stdout(Stdio::piped())
		.stderr(Stdio::piped());
	for k in DANGEROUS_ENV {
		cmd.env_remove(k);
	}
	// SAFETY: only async-signal-safe calls (dup2, fcntl) between fork and exec.
	unsafe {
		cmd.pre_exec(move || {
			let rc = if child_fd == 3 {
				// already fd 3 but close-on-exec: clear the flag
				libc::fcntl(3, libc::F_SETFD, 0)
			} else {
				libc::dup2(child_fd, 3)
			};
			if rc < 0 { Err(std::io::Error::last_os_error()) } else { Ok(()) }
		});
	}
	let mut child = cmd.spawn()?;
	drop(child_end);

	if let Some(p) = child.stdout.take() {
		forward("stdout", p);
	}
	if let Some(p) = child.stderr.take() {
		forward("stderr", p);
	}

	let (to_host, outgoing) = mpsc::channel::<Vec<u8>>();
	let mut writer = parent.try_clone()?;
	std::thread::spawn(move || {
		// Ends when the PtyHost (the sender) is dropped or the child is gone.
		while let Ok(line) = outgoing.recv() {
			if writer.write_all(&line).is_err() {
				break;
			}
		}
	});
	let (tx, rx) = mpsc::channel();
	let reader = parent;
	std::thread::spawn(move || {
		for line in BufReader::new(reader).lines().map_while(Result::ok) {
			match serde_json::from_str(&line) {
				Ok(v) => {
					if tx.send(v).is_err() {
						break;
					}
				}
				Err(e) => eprintln!("[ptyHost] bad IPC line: {e}"),
			}
		}
	});

	Ok(PtyHost { child, writer: to_host, receiver: Some(rx) })
}

const PTY_HOST: &str = "ptyHost";

#[derive(Default)]
struct State {
	/// Frames sent before the host's `Initialize`; its `process.on('message')` is not attached yet.
	outbox: Option<Vec<String>>,
	calls: HashMap<i32, oneshot::Sender<Result<Ipc, CallError>>>,
	events: HashMap<i32, fmpsc::UnboundedSender<Ipc>>,
	dead: bool,
	/// Killed by `restartPtyHost`: its exit is not a crash.
	retired: bool,
}

/// A client of the host's channels (upstream's `ChannelClient` over `ipc.cp.ts`).
struct Client {
	host: Mutex<PtyHost>,
	next_id: AtomicI32,
	state: Mutex<State>,
}

impl Client {
	/// `on_exit` runs on the reader thread once the child is gone and reaped, with its exit code.
	fn connect(mut host: PtyHost, on_exit: Box<dyn FnOnce(&Arc<Client>, i32) + Send>) -> Arc<Client> {
		let receiver = host.receiver.take().expect("receiver not taken yet");
		let client = Arc::new(Client { host: Mutex::new(host), next_id: AtomicI32::new(1), state: Mutex::new(State { outbox: Some(Vec::new()), ..State::default() }) });
		let reader = client.clone();
		std::thread::spawn(move || {
			for message in receiver {
				reader.handle(&message);
			}
			// The child exited: fail what is waiting, reap it, tell the channel.
			{
				let mut state = reader.state.lock().unwrap();
				state.dead = true;
				state.calls.clear();
				state.events.clear();
			}
			let code = {
				let mut host = reader.host.lock().unwrap();
				let _ = host.child.kill();
				host.child.wait().ok().and_then(|s| s.code()).unwrap_or(-1)
			};
			on_exit(&reader, code);
		});
		client
	}

	fn handle(&self, message: &Value) {
		let Some(bytes) = message.as_str().and_then(|s| STANDARD.decode(s).ok()) else {
			return eprintln!("[ptyHost] bad frame: not a base64 string");
		};
		let response = match Response::decode(&bytes) {
			Ok(r) => r,
			Err(e) => return eprintln!("[ptyHost] bad frame: {e:?}"),
		};
		let mut state = self.state.lock().unwrap();
		match response {
			Response::Initialize => {
				for line in state.outbox.take().unwrap_or_default() {
					let _ = self.host.lock().unwrap().send(&Value::String(line));
				}
			}
			Response::PromiseSuccess { id, data } => reply(&mut state, id, Ok(data)),
			Response::PromiseError { id, error } => reply(&mut state, id, Err(CallError::Error(error))),
			Response::PromiseErrorObj { id, data } => reply(&mut state, id, Err(CallError::Value(data))),
			Response::EventFire { id, data } => {
				if let Some(tx) = state.events.get(&id) {
					let _ = tx.unbounded_send(data);
				}
			}
		}
	}

	fn send(&self, request: &Request) {
		let line = STANDARD.encode(request.encode());
		let mut state = self.state.lock().unwrap();
		match state.outbox.as_mut() {
			Some(outbox) => outbox.push(line),
			None => {
				let _ = self.host.lock().unwrap().send(&Value::String(line));
			}
		}
	}

	fn call(self: &Arc<Self>, channel: &str, name: &str, arg: Ipc) -> BoxFuture<'static, Result<Ipc, CallError>> {
		let id = self.next_id.fetch_add(1, Ordering::Relaxed);
		let (tx, rx) = oneshot::channel();
		{
			let mut state = self.state.lock().unwrap();
			if state.dead {
				return futures::future::ready(Err(gone())).boxed();
			}
			state.calls.insert(id, tx);
		}
		self.send(&Request::Promise { id, channel: channel.into(), name: name.into(), arg });
		let cancel = Cancel { id, client: self.clone() };
		async move {
			let _cancel = cancel;
			rx.await.unwrap_or_else(|_| Err(gone()))
		}
		.boxed()
	}

	fn listen(self: &Arc<Self>, channel: &str, name: &str, arg: Ipc) -> Result<EventStream, CallError> {
		let id = self.next_id.fetch_add(1, Ordering::Relaxed);
		let (tx, rx) = fmpsc::unbounded();
		{
			let mut state = self.state.lock().unwrap();
			if state.dead {
				return Err(gone());
			}
			state.events.insert(id, tx);
		}
		self.send(&Request::EventListen { id, channel: channel.into(), name: name.into(), arg });
		Ok(Events { id, client: self.clone(), rx }.boxed())
	}

	fn kill(&self) {
		let _ = self.host.lock().unwrap().child.kill();
	}
}

fn gone() -> CallError {
	CallError::message("The pty host exited")
}

fn reply(state: &mut State, id: i32, result: Result<Ipc, CallError>) {
	if let Some(tx) = state.calls.remove(&id) {
		let _ = tx.send(result);
	}
}

/// Dropping a pending call (the renderer cancelled it) sends `PromiseCancel`, as `ChannelClient` does.
struct Cancel {
	id: i32,
	client: Arc<Client>,
}

impl Drop for Cancel {
	fn drop(&mut self) {
		if self.client.state.lock().unwrap().calls.remove(&self.id).is_some() {
			self.client.send(&Request::PromiseCancel { id: self.id });
		}
	}
}

/// One `EventListen` subscription; dropping it sends `EventDispose`.
struct Events {
	id: i32,
	client: Arc<Client>,
	rx: fmpsc::UnboundedReceiver<Ipc>,
}

impl Stream for Events {
	type Item = Ipc;
	fn poll_next(mut self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<Option<Ipc>> {
		Pin::new(&mut self.rx).poll_next(cx)
	}
}

impl Drop for Events {
	fn drop(&mut self) {
		if self.client.state.lock().unwrap().events.remove(&self.id).is_some() {
			self.client.send(&Request::EventDispose { id: self.id });
		}
	}
}

/// Upstream's `Constants.MaxRestarts`.
const MAX_RESTARTS: u32 = 5;

type Listeners = Mutex<Vec<fmpsc::UnboundedSender<Ipc>>>;

struct Shared {
	spawner: Box<dyn Fn() -> std::io::Result<PtyHost> + Send + Sync>,
	client: Mutex<Option<Arc<Client>>>,
	restarts: AtomicU32,
	on_start: Listeners,
	on_exit: Listeners,
}

fn fire(listeners: &Listeners, data: Ipc) {
	listeners.lock().unwrap().retain(|tx| tx.unbounded_send(data.clone()).is_ok());
}

impl Shared {
	fn start(self: &Arc<Self>) -> Result<Arc<Client>, CallError> {
		let host = (self.spawner)().map_err(|e| CallError::message(format!("Could not start the pty host: {e}")))?;
		let shared = self.clone();
		Ok(Client::connect(host, Box::new(move |dead, code| shared.host_exited(dead, code))))
	}

	/// Upstream's `onDidProcessExit` handler: tell listeners, then start a new host, at most
	/// `MAX_RESTARTS + 1` times (upstream checks `_restartCount <= MaxRestarts` before counting).
	fn host_exited(self: &Arc<Self>, dead: &Arc<Client>, code: i32) {
		// `restartPtyHost` sets `retired` under the slot lock, so checking under it too means a restart
		// either already owns the replacement and its start event, or has not begun.
		let mut slot = self.client.lock().unwrap();
		if dead.state.lock().unwrap().retired {
			return;
		}
		fire(&self.on_exit, Ipc::Int(code));
		if self.restarts.fetch_add(1, Ordering::Relaxed) > MAX_RESTARTS {
			return eprintln!("[ptyHost] terminated unexpectedly with code {code}, giving up");
		}
		// A call may already have started the replacement; listeners still need onPtyHostStart, after the exit.
		if slot.as_ref().is_some_and(|c| Arc::ptr_eq(c, dead)) {
			match self.start() {
				Ok(client) => *slot = Some(client),
				Err(e) => return eprintln!("[ptyHost] restart failed: {e:?}"),
			}
		}
		drop(slot);
		fire(&self.on_start, Ipc::Undefined);
	}
}

/// The renderer's `localPty` channel. One pty host per app, started by the first call that needs it.
pub struct Channel {
	shared: Arc<Shared>,
}

impl Channel {
	pub fn new(app_root: PathBuf) -> Self {
		Self::with_spawner(Box::new(move || spawn(&app_root)))
	}

	fn with_spawner(spawner: Box<dyn Fn() -> std::io::Result<PtyHost> + Send + Sync>) -> Self {
		Channel { shared: Arc::new(Shared { spawner, client: Mutex::new(None), restarts: AtomicU32::new(0), on_start: Mutex::default(), on_exit: Mutex::default() }) }
	}

	fn client(&self) -> Result<Arc<Client>, CallError> {
		let mut slot = self.shared.client.lock().unwrap();
		if let Some(client) = slot.as_ref() {
			if !client.state.lock().unwrap().dead {
				return Ok(client.clone());
			}
			if self.shared.restarts.load(Ordering::Relaxed) > MAX_RESTARTS {
				return Err(CallError::message("The pty host kept crashing and was not restarted"));
			}
		}
		let client = self.shared.start()?;
		*slot = Some(client.clone());
		Ok(client)
	}
}

impl ServerChannel for Channel {
	fn call(&self, _ctx: &str, command: &str, arg: Ipc) -> BoxFuture<'static, Result<Ipc, CallError>> {
		if command == "restartPtyHost" {
			// Upstream `restartPtyHost`: dispose and start, no exit event, not counted as a crash.
			let mut slot = self.shared.client.lock().unwrap();
			let old = slot.take();
			if let Some(old) = &old {
				old.state.lock().unwrap().retired = true;
			}
			let started = self.shared.start().map(|client| *slot = Some(client));
			drop(slot);
			if started.is_ok() {
				fire(&self.shared.on_start, Ipc::Undefined);
			}
			return async move {
				// Upstream `_disposePtyHost`: `shutdownAll` first so the old host ends its shells instead of orphaning them.
				// shortcut: bounded 2 s wait, then SIGKILL; upstream fires and forgets.
				if let Some(old) = old {
					let _ = tokio::time::timeout(std::time::Duration::from_secs(2), old.call(PTY_HOST, "shutdownAll", Ipc::Undefined)).await;
					old.kill();
				}
				started.map(|_| Ipc::Undefined)
			}
			.boxed();
		}
		match self.client() {
			Ok(client) => client.call(PTY_HOST, command, arg),
			Err(e) => futures::future::ready(Err(e)).boxed(),
		}
	}

	fn listen(&self, _ctx: &str, event: &str, arg: Ipc) -> Result<EventStream, CallError> {
		let listeners = match event {
			"onPtyHostStart" => &self.shared.on_start,
			"onPtyHostExit" => &self.shared.on_exit,
			// shortcut: no heartbeat channel, the unresponsive notice never shows; port it if hung hosts are seen
			"onPtyHostUnresponsive" | "onPtyHostResponsive" => return Ok(futures::stream::pending().boxed()),
			_ => return self.client()?.listen(PTY_HOST, event, arg),
		};
		let (tx, rx) = fmpsc::unbounded();
		listeners.lock().unwrap().push(tx);
		Ok(rx.boxed())
	}
}

#[cfg(test)]
mod tests {
	use super::*;
	use std::time::Duration;

	#[test]
	fn message_round_trips_over_node_ipc() {
		let script = "process.on('message', m => process.send({echo: m}))";
		let mut host = spawn_node(&["-e".into(), script.into()], &[]).expect("spawn node");
		host.send(&serde_json::json!({"a": [1, "two"]})).unwrap();
		let got = host.receiver.take().unwrap().recv_timeout(Duration::from_secs(10)).unwrap();
		assert_eq!(got, serde_json::json!({"echo": {"a": [1, "two"]}}));
	}

	fn frame(bytes: Vec<u8>) -> String {
		STANDARD.encode(bytes)
	}

	/// A fake host: sends `Initialize` late, answers the first request with a canned success for
	/// id 1 and the second with an event for listener id 2.
	#[tokio::test]
	async fn calls_and_events_round_trip_through_the_bridge() {
		let init = frame(Response::Initialize.encode());
		let ok = frame(Response::PromiseSuccess { id: 1, data: Ipc::String("zsh".into()) }.encode());
		let fire = frame(Response::EventFire { id: 2, data: Ipc::Int(7) }.encode());
		let script = format!("let n=0; process.on('message', m => {{ n++; if (n==1) process.send('{ok}'); if (n==2) process.send('{fire}'); }}); setTimeout(() => process.send('{init}'), 200);");
		let host = spawn_node(&["-e".into(), script], &[]).expect("spawn node");
		let client = Client::connect(host, Box::new(|_, _| {}));
		// Both requests are made before Initialize arrives: they must be queued, in order.
		let call = client.call(PTY_HOST, "getDefaultSystemShell", Ipc::Undefined);
		let mut events = client.listen(PTY_HOST, "onProcessData", Ipc::Undefined).unwrap();
		assert_eq!(call.await.unwrap(), Ipc::String("zsh".into()));
		assert_eq!(events.next().await, Some(Ipc::Int(7)));
	}

	/// Waits until `client`'s child has exited and the reader marked it dead.
	async fn until_dead(client: &Client) {
		while !client.state.lock().unwrap().dead {
			tokio::time::sleep(Duration::from_millis(20)).await;
		}
	}

	/// After six crashes (upstream's count) a dead host is not replaced.
	#[tokio::test]
	async fn restarts_are_capped() {
		let channel = Channel::with_spawner(Box::new(|| spawn_node(&["-e".into(), "".into()], &[])));
		let dead = Client::connect(channel.shared.spawner.as_ref()().unwrap(), Box::new(|_, _| {}));
		tokio::time::timeout(Duration::from_secs(20), until_dead(&dead)).await.unwrap();
		*channel.shared.client.lock().unwrap() = Some(dead);
		channel.shared.restarts.store(MAX_RESTARTS + 1, Ordering::Relaxed);
		let err = channel.call("", "getDefaultSystemShell", Ipc::Undefined).await.unwrap_err();
		assert!(format!("{err:?}").contains("kept crashing"), "{err:?}");
	}

	/// A requested restart starts a new host and fires onPtyHostStart, but is no crash: no
	/// onPtyHostExit and no count.
	#[tokio::test]
	async fn manual_restart_is_not_a_crash() {
		let channel = Channel::with_spawner(Box::new(|| spawn_node(&["-e".into(), "setInterval(()=>{},1000)".into()], &[])));
		let mut exit = channel.listen("", "onPtyHostExit", Ipc::Undefined).unwrap();
		let mut start = channel.listen("", "onPtyHostStart", Ipc::Undefined).unwrap();
		let first = channel.client().unwrap();
		channel.call("", "restartPtyHost", Ipc::Undefined).await.unwrap();
		assert_eq!(start.next().await, Some(Ipc::Undefined));
		let t = Duration::from_secs(20);
		tokio::time::timeout(t, until_dead(&first)).await.unwrap();
		assert!(tokio::time::timeout(Duration::from_millis(500), exit.next()).await.is_err());
		assert_eq!(channel.shared.restarts.load(Ordering::Relaxed), 0);
		assert!(!Arc::ptr_eq(&first, &channel.client().unwrap()));
	}

	/// The first child exits with code 3 without answering; the second answers.
	#[tokio::test]
	async fn a_crashed_host_is_restarted() {
		let marker = std::env::temp_dir().join(format!("tenacity-pty-test-{}", std::process::id()));
		let _ = std::fs::remove_file(&marker);
		let init = frame(Response::Initialize.encode());
		let ok = frame(Response::PromiseSuccess { id: 1, data: Ipc::String("zsh".into()) }.encode());
		let script = format!(
			"const fs=require('fs'); const m={:?}; if(!fs.existsSync(m)){{ fs.writeFileSync(m,'1'); setTimeout(()=>process.exit(3),200); }} else {{ process.on('message',()=>process.send('{ok}')); process.send('{init}'); }}",
			marker.to_string_lossy()
		);
		let channel = Channel::with_spawner(Box::new(move || spawn_node(&["-e".into(), script.clone()], &[])));
		let mut exit = channel.listen("", "onPtyHostExit", Ipc::Undefined).unwrap();
		let mut start = channel.listen("", "onPtyHostStart", Ipc::Undefined).unwrap();
		let first = channel.call("", "getDefaultSystemShell", Ipc::Undefined);
		assert!(first.await.is_err());
		let t = Duration::from_secs(20);
		assert_eq!(tokio::time::timeout(t, exit.next()).await.unwrap(), Some(Ipc::Int(3)));
		assert_eq!(tokio::time::timeout(t, start.next()).await.unwrap(), Some(Ipc::Undefined));
		let second = channel.call("", "getDefaultSystemShell", Ipc::Undefined);
		assert_eq!(second.await.unwrap(), Ipc::String("zsh".into()));
		let _ = std::fs::remove_file(&marker);
	}
}
