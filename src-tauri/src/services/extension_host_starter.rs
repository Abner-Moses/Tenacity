//! `extensionHostStarter` channel. Port of `ExtensionHostStarter`
//! (`platform/extensions/electron-main/extensionHostStarter.ts`), 4.2a: spawn Node, forward
//! stdout/stderr/exit, kill. 4.2b: `start` also hands the host its MessagePort. The workbench opens
//! the renderer end first (`ipcMessagePort.acquire(responseChannel, responseNonce)`, `message_port::Ports`);
//! we send the host a parent-port message carrying that port's socket (`ipc.tenacityPort.ts`).
//! `onDynamicMessage` never fires: nothing sends it.

use std::collections::HashMap;
use std::io::Read;
use std::os::unix::process::ExitStatusExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::mpsc;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use futures::channel::mpsc::{UnboundedSender, unbounded};
use futures::future::{BoxFuture, FutureExt, ready};
use futures::stream::StreamExt;
use serde_json::json;
use vscode_ipc::{CallError, EventStream, ServerChannel, Value};

use super::message_port::{self, Ports};
use super::node::{DANGEROUS_ENV, node_path};

const EVENTS: [&str; 4] = ["onDynamicStdout", "onDynamicStderr", "onDynamicMessage", "onDynamicExit"];

type ListenerMap = HashMap<(&'static str, String), Vec<UnboundedSender<Value>>>;

/// Event subscribers by (event, extension host id).
#[derive(Default)]
struct Listeners(Mutex<ListenerMap>);

impl Listeners {
	fn emit(&self, event: &'static str, id: &str, value: Value) {
		if let Some(senders) = self.0.lock().unwrap().get_mut(&(event, id.to_string())) {
			senders.retain(|s| s.unbounded_send(value.clone()).is_ok());
		}
	}
}

struct Host {
	pid: u32,
	exited: Arc<Mutex<bool>>,
}

#[derive(Default)]
struct Inner {
	listeners: Arc<Listeners>,
	/// `None`: created, not started yet. An exited host is removed, like upstream.
	hosts: Arc<Mutex<HashMap<String, Option<Host>>>>,
	last_id: AtomicU32,
}

impl Inner {
	/// Spawns `node args` for host `id`; output and exit become events. `on_exit` runs last, after the
	/// exit event. Returns the pid.
	fn spawn(&self, id: &str, node: &Path, args: &[String], env: &[(String, String)], on_exit: Box<dyn FnOnce() + Send>) -> std::io::Result<u32> {
		let mut child = Command::new(node)
			.args(args)
			.env_clear()
			.envs(env.iter().cloned())
			.stdin(Stdio::null())
			.stdout(Stdio::piped())
			.stderr(Stdio::piped())
			.spawn()?;
		let pid = child.id();
		let exited = Arc::new(Mutex::new(false));
		self.hosts.lock().unwrap().insert(id.to_string(), Some(Host { pid, exited: exited.clone() }));

		let (done_tx, done_rx) = mpsc::channel::<()>();
		let pump = |mut pipe: Box<dyn Read + Send>, event: &'static str| {
			let (listeners, id, done) = (self.listeners.clone(), id.to_string(), done_tx.clone());
			std::thread::spawn(move || {
				let mut buf = [0u8; 8192];
				// shortcut: a multi-byte character split across reads becomes U+FFFD (upstream decodes per chunk too).
				while let Ok(n) = pipe.read(&mut buf) {
					if n == 0 {
						break;
					}
					listeners.emit(event, &id, Value::String(String::from_utf8_lossy(&buf[..n]).into_owned()));
				}
				let _ = done.send(());
			});
		};
		pump(Box::new(child.stdout.take().unwrap()), "onDynamicStdout");
		pump(Box::new(child.stderr.take().unwrap()), "onDynamicStderr");
		drop(done_tx);
		let (listeners, id, hosts) = (self.listeners.clone(), id.to_string(), self.hosts.clone());
		std::thread::spawn(move || {
			// Wait without reaping, then flag under the lock, then reap: `signal` holding the lock with the flag
			// unset therefore always hits our unreaped child, never a recycled pid.
			wait_exit(pid);
			*exited.lock().unwrap() = true;
			let status = child.wait();
			// Deliver the output before the exit, but a grandchild holding a pipe open must not delay it past ~1 s.
			let deadline = std::time::Instant::now() + Duration::from_secs(1);
			for _ in 0..2 {
				let _ = done_rx.recv_timeout(deadline.saturating_duration_since(std::time::Instant::now()));
			}
			let (code, signal) = match status {
				Ok(s) => (s.code(), s.signal().map(signal_name)),
				Err(_) => (None, None),
			};
			listeners.emit("onDynamicExit", &id, Value::Object(json!({ "code": code, "signal": signal })));
			hosts.lock().unwrap().remove(&id);
			on_exit();
		});
		Ok(pid)
	}

	/// The running host, if any. Unknown, unstarted and exited ids are all `None` (upstream: "already gone!").
	fn host(&self, id: &str) -> Option<(u32, Arc<Mutex<bool>>)> {
		let hosts = self.hosts.lock().unwrap();
		hosts.get(id)?.as_ref().map(|h| (h.pid, h.exited.clone()))
	}

	fn kill(&self, id: &str) {
		if let Some((pid, exited)) = self.host(id) {
			signal(pid, &exited);
		}
	}
}

/// SIGTERM unless the child was already flagged as exited (see the waiter thread in `spawn`).
fn signal(pid: u32, exited: &Mutex<bool>) {
	if !*exited.lock().unwrap() {
		// SAFETY: the child is not yet reaped (the flag is set before reaping), so the pid is still ours.
		unsafe { libc::kill(pid as i32, libc::SIGTERM) };
	}
}

/// Blocks until `pid` has exited, leaving it unreaped for `Child::wait`.
fn wait_exit(pid: u32) {
	// SAFETY: `info` is plain output memory; WNOWAIT leaves the zombie in place.
	unsafe {
		let mut info: libc::siginfo_t = std::mem::zeroed();
		while libc::waitid(libc::P_PID, pid as libc::id_t, &mut info, libc::WEXITED | libc::WNOWAIT) != 0
			&& std::io::Error::last_os_error().kind() == std::io::ErrorKind::Interrupted
		{}
	}
}

fn signal_name(s: i32) -> &'static str {
	// shortcut: macOS signal numbers only (libc constants); Windows has no signals anyway.
	match s {
		libc::SIGHUP => "SIGHUP",
		libc::SIGINT => "SIGINT",
		libc::SIGQUIT => "SIGQUIT",
		libc::SIGILL => "SIGILL",
		libc::SIGTRAP => "SIGTRAP",
		libc::SIGABRT => "SIGABRT",
		libc::SIGEMT => "SIGEMT",
		libc::SIGFPE => "SIGFPE",
		libc::SIGKILL => "SIGKILL",
		libc::SIGBUS => "SIGBUS",
		libc::SIGSEGV => "SIGSEGV",
		libc::SIGSYS => "SIGSYS",
		libc::SIGPIPE => "SIGPIPE",
		libc::SIGALRM => "SIGALRM",
		libc::SIGTERM => "SIGTERM",
		libc::SIGURG => "SIGURG",
		libc::SIGSTOP => "SIGSTOP",
		libc::SIGTSTP => "SIGTSTP",
		libc::SIGCONT => "SIGCONT",
		libc::SIGCHLD => "SIGCHLD",
		libc::SIGTTIN => "SIGTTIN",
		libc::SIGTTOU => "SIGTTOU",
		libc::SIGIO => "SIGIO",
		libc::SIGXCPU => "SIGXCPU",
		libc::SIGXFSZ => "SIGXFSZ",
		libc::SIGVTALRM => "SIGVTALRM",
		libc::SIGPROF => "SIGPROF",
		libc::SIGWINCH => "SIGWINCH",
		libc::SIGINFO => "SIGINFO",
		libc::SIGUSR1 => "SIGUSR1",
		libc::SIGUSR2 => "SIGUSR2",
		_ => "SIGUNKNOWN",
	}
}

// Upstream `dispose` does not kill hosts, but quitting the app must not orphan them.
// shortcut: this runs only if the channel is dropped. After a hard exit `VSCODE_PARENT_PID`
// makes bootstrap-fork end the host within 5 s. Kill from `lifecycle` at quit if that is too slow.
impl Drop for Inner {
	fn drop(&mut self) {
		for host in self.hosts.lock().unwrap().values().flatten() {
			signal(host.pid, &host.exited);
		}
	}
}

/// Where the Python extension finds the bundled Ruff and ty: `<repo>/.build/tools` in dev
/// (scripts/fetch-python-tools.mjs), `<Resources>/tools` in a bundle. Unset when neither exists.
/// shortcut: the bundle path assumes app_root is `<Resources>/app`; verify when Level 8 packaging lands.
fn tools_dir(app_root: &Path) -> Option<PathBuf> {
	[app_root.join(".build/tools"), app_root.join("../tools")].into_iter().find(|p| p.is_dir()).and_then(|p| p.canonicalize().ok())
}

/// The parent-port message that gives the host its port (`ports` are socket paths, see `ipc.tenacityPort.ts`).
fn parent_message(port_path: &Path) -> Vec<u8> {
	json!({ "data": null, "ports": [port_path] }).to_string().into_bytes()
}

/// One instance per window: the hosts it starts belong to that window and die with it.
pub struct Channel {
	app_root: PathBuf,
	user_data: PathBuf,
	label: String,
	ports: Arc<Ports>,
	inner: Arc<Inner>,
}

impl Channel {
	pub fn new(app_root: PathBuf, user_data: PathBuf, label: String, ports: Arc<Ports>) -> Self {
		Self { app_root, user_data, label, ports, inner: Arc::default() }
	}

	async fn start(inner: Arc<Inner>, app_root: PathBuf, user_data: PathBuf, label: String, ports: Arc<Ports>, id: String, opts: serde_json::Value) -> Result<Value, CallError> {
		match inner.hosts.lock().unwrap().get(&id) {
			None => return Err(CallError::message("Unknown extension host!")),
			Some(Some(_)) => return Err(CallError::message("Extension host already started")),
			Some(None) => {}
		}
		let nonce = opts["responseNonce"].as_str().filter(|n| message_port::valid_nonce(n)).ok_or_else(|| CallError::message("Extension host start needs a valid responseNonce"))?.to_string();
		let renderer_port = ports.claim(&label, &nonce).await.ok_or_else(|| CallError::message("The window did not open the extension host's MessagePort"))?;
		// A failed start must not leave the claimed port registered.
		let started = Self::launch(&inner, &app_root, &user_data, &label, &ports, &id, &opts, &nonce, renderer_port);
		if started.is_err() {
			ports.remove(&label, &nonce);
		}
		started
	}

	#[allow(clippy::too_many_arguments)]
	fn launch(inner: &Inner, app_root: &Path, user_data: &Path, label: &str, ports: &Arc<Ports>, id: &str, opts: &serde_json::Value, nonce: &str, renderer_port: Arc<message_port::Port>) -> Result<Value, CallError> {
		// The host connects to this socket (its `process.parentPort`); it carries the renderer port's path, once.
		// Closing it (when the host is gone) is also what ends a host whose app died.
		// The receiver is dropped: nothing ever sends on the parent port from the host.
		let (unused, _) = std::sync::mpsc::channel();
		let parent = message_port::open(user_data, unused).map_err(|e| CallError::message(format!("Cannot start extension host: {e}")))?;
		parent.send(parent_message(renderer_port.path())).map_err(|e| CallError::message(format!("Cannot start extension host: {e}")))?;
		// Only what the workbench passes (null/undefined = not set); never our own environment.
		let mut env: Vec<(String, String)> =
			opts["env"].as_object().into_iter().flatten().filter_map(|(k, v)| Some((k.clone(), v.as_str()?.to_string()))).collect();
		env.retain(|(k, _)| !DANGEROUS_ENV.contains(&k.as_str()));
		env.push(("VSCODE_PARENT_PID".into(), std::process::id().to_string()));
		env.push(("VSCODE_TENACITY_PARENT_PORT".into(), parent.path().to_string_lossy().into_owned()));
		env.push(("VSCODE_ESM_ENTRYPOINT".into(), "vs/workbench/api/node/extensionHostProcess".into()));
		env.push(("VSCODE_HANDLES_UNCAUGHT_ERRORS".into(), "true".into()));
		if let Some(tools) = tools_dir(app_root) {
			env.push(("TENACITY_TOOLS_DIR".into(), tools.to_string_lossy().into_owned()));
		}
		let mut args: Vec<String> = opts["execArgv"].as_array().into_iter().flatten().filter_map(|v| v.as_str().map(String::from)).collect();
		args.extend([
			app_root.join("out/bootstrap-fork.js").to_string_lossy().into_owned(),
			"--type=extensionHost".into(),
			"--skipWorkspaceStorageLock".into(),
		]);
		let on_exit = {
			let (ports, label, nonce) = (ports.clone(), label.to_owned(), nonce.to_owned());
			// Holds the parent socket (and the renderer port) open exactly as long as the host runs.
			Box::new(move || {
				ports.remove(&label, &nonce);
				drop((parent, renderer_port));
			})
		};
		let pid = inner.spawn(id, &node_path(), &args, &env, on_exit).map_err(|e| CallError::message(format!("Cannot start extension host: {e}")))?;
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
				self.inner.hosts.lock().unwrap().insert(id.clone(), None);
				Ok(Value::Object(json!({ "id": id })))
			}
			"start" => {
				let (inner, app_root, user_data, label, ports) = (self.inner.clone(), self.app_root.clone(), self.user_data.clone(), self.label.clone(), self.ports.clone());
				return Self::start(inner, app_root, user_data, label, ports, id, arg[1].clone()).boxed();
			}
			// shortcut: no inspect port (ROADMAP 4.2); like a host started without one.
			"enableInspectPort" => Ok(Value::Object(json!(false))),
			"kill" => {
				self.inner.kill(&id);
				Ok(Value::Undefined)
			}
			"waitForExit" => {
				let waited = self.inner.host(&id);
				let max = arg[1].as_u64().unwrap_or(0);
				return async move {
					let Some((_, exited)) = waited else { return Ok(Value::Undefined) };
					let mut left = max;
					while !*exited.lock().unwrap() && left > 0 {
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
		inner.spawn(id, &node_path(), &["-e".into(), script.into()], &[], Box::new(|| {})).unwrap()
	}

	fn test_channel() -> Channel {
		let dir = std::env::temp_dir().join(format!("tn-exthost-{}", std::process::id()));
		Channel::new(PathBuf::new(), dir, "w".into(), Arc::default())
	}

	#[test]
	fn tools_dir_is_found_only_when_it_exists() {
		let root = std::env::temp_dir().join(format!("tn-tools-{}", std::process::id()));
		std::fs::create_dir_all(&root).unwrap();
		assert_eq!(tools_dir(&root), None);
		std::fs::create_dir_all(root.join(".build/tools")).unwrap();
		assert_eq!(tools_dir(&root), Some(root.join(".build/tools").canonicalize().unwrap()));
		std::fs::remove_dir_all(&root).unwrap();
	}

	#[test]
	fn parent_message_carries_the_port_path() {
		let m: serde_json::Value = serde_json::from_slice(&parent_message(Path::new("/a/1-ab.sock"))).unwrap();
		assert_eq!(m, json!({ "data": null, "ports": ["/a/1-ab.sock"] }));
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

	/// Once the exit is flagged the pid may be recycled: `signal` must not touch it.
	#[test]
	fn no_signal_after_exit_is_flagged() {
		let mut sleeper = std::process::Command::new("sleep").arg("30").spawn().unwrap();
		signal(sleeper.id(), &Mutex::new(true));
		assert!(sleeper.try_wait().unwrap().is_none());
		signal(sleeper.id(), &Mutex::new(false));
		assert!(sleeper.wait().unwrap().signal() == Some(libc::SIGTERM));
	}

	#[tokio::test]
	async fn kill_ends_a_running_child() {
		let inner = Inner::default();
		let mut exit = subscribe(&inner, "onDynamicExit", "1");
		run(&inner, "1", "setInterval(() => {}, 1000)");
		inner.kill("1");
		assert_eq!(exit.next().await, Some(Value::Object(json!({ "code": null, "signal": "SIGTERM" }))));
		inner.kill("nope");
	}

	#[tokio::test]
	async fn env_is_cleared_and_unknown_ids_behave_like_upstream() {
		let channel = test_channel();
		let mut out = channel.listen("", "onDynamicStdout", Value::String("7".into())).unwrap();
		run(&channel.inner, "7", "console.log(process.env.NODE_OPTIONS ?? 'none')");
		assert_eq!(next(&mut out).await, Value::String("none\n".into()));
		let unknown = Value::Array(vec![Value::String("99".into())]);
		channel.call("", "kill", unknown).await.unwrap();
		channel.call("", "waitForExit", Value::Array(vec![Value::String("99".into()), Value::Int(10)])).await.unwrap();
		let started = channel.call("", "start", Value::Array(vec![Value::String("99".into()), Value::Object(json!({}))])).await;
		assert!(started.is_err());
	}

	#[tokio::test]
	async fn channel_commands() {
		let channel = test_channel();
		let id = channel.call("", "createExtensionHost", Value::Array(vec![])).await.unwrap().into_json()["id"].clone();
		assert_eq!(id, "1");
		let mut exit = channel.listen("", "onDynamicExit", Value::String("1".into())).unwrap();
		let start = |opts: serde_json::Value| channel.call("", "start", Value::Array(vec![Value::String("1".into()), Value::Object(opts)]));
		assert!(start(json!({ "env": {} })).await.is_err(), "no responseNonce");
		let (tx, _rx) = std::sync::mpsc::channel();
		let port = message_port::open(&channel.user_data, tx).unwrap();
		channel.ports.insert_for_test("w", "n-1", port);
		// A bad entry point makes node exit non-zero; `start` still answers with a pid.
		let started = start(json!({ "env": {}, "responseNonce": "n-1" })).await.unwrap();
		assert!(started.into_json()["pid"].as_u64().unwrap() > 0);
		channel.call("", "waitForExit", Value::Array(vec![Value::String("1".into()), Value::Int(10_000)])).await.unwrap();
		assert_ne!(next(&mut exit).await.into_json()["code"], 0);
		let _ = std::fs::remove_dir_all(&channel.user_data);
	}

	#[tokio::test]
	async fn failed_start_removes_the_claimed_port() {
		// A regular file as user-data dir makes the parent socket fail after the claim.
		let file = std::env::temp_dir().join(format!("tn-exthost-file-{}", std::process::id()));
		std::fs::write(&file, "").unwrap();
		let channel = Channel::new(PathBuf::new(), file.clone(), "w".into(), Arc::default());
		channel.call("", "createExtensionHost", Value::Array(vec![])).await.unwrap();
		let (tx, _rx) = std::sync::mpsc::channel();
		let dir = std::env::temp_dir().join(format!("tn-exthost-fail-{}", std::process::id()));
		let port = message_port::open(&dir, tx).unwrap();
		channel.ports.insert_for_test("w", "n-1", port);
		let opts = json!({ "env": {}, "responseNonce": "n-1" });
		let started = channel.call("", "start", Value::Array(vec![Value::String("1".into()), Value::Object(opts)])).await;
		assert!(started.is_err());
		assert!(channel.ports.claim("w", "n-1").await.is_none(), "port removed");
		std::fs::remove_file(file).unwrap();
		let _ = std::fs::remove_dir_all(dir);
	}
}
