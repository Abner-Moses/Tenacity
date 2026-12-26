//! The shared process (extension management, Open VSX): upstream runs `sharedProcessMain` as an
//! Electron utility process (`platform/sharedProcess/electron-main/sharedProcess.ts`). Here it is
//! plain Node with a `process.parentPort` made from a Unix socket (W13, `ipc.tenacityPort.ts`).
//!
//! Over that socket the parent port carries JSON `{"data": <json>, "ports": [<socket path>]}`;
//! each path is a new port (message_port.rs) that Node connects to. Rust is:
//! - the parent: sends the configuration, reads `ipcReady` / `initDone`;
//! - the `main` client of the shared process: serves the channels it calls (logger, storage, ...);
//! - the broker of each window's connection: `request` hands the shared process the socket of the
//!   port the preload opened (message_port.rs).
//!
//! shortcut: no `exit` lifecycle message at quit (the shared process exits when its parent socket
//! closes, so its `onWillShutdown` listeners do not run).

use std::process::{Child, Command};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use serde_json::{Value, json};
use tauri::{AppHandle, Manager};
use tokio::sync::watch;

use super::message_port::{self, PARENT_PORT_ENV, Port, Ports, port_message, valid_nonce};
use super::node::{node_path, spawn_host};
use crate::window_config::Main;

const IPC_READY: &str = "vscode:shared-process->electron-main=ipc-ready";
const INIT_DONE: &str = "vscode:shared-process->electron-main=init-done";
/// Upstream `SharedProcessChannelConnection` / `SharedProcessRawConnection`: request -> response.
const CONNECTIONS: [(&str, &str); 2] = [
	("vscode:createSharedProcessChannelConnection", "vscode:createSharedProcessChannelConnectionResult"),
	("vscode:createSharedProcessRawConnection", "vscode:createSharedProcessRawConnectionResult"),
];

/// The response channel for a window's request channel; `None` for anything else.
pub fn response_channel(request: &str) -> Option<&'static str> {
	CONNECTIONS.iter().find(|(req, _)| *req == request).map(|(_, res)| *res)
}

/// How long a window waits for `initDone`; a process that is alive but stuck would park it forever.
const READY_TIMEOUT: Duration = Duration::from_secs(60);
/// Restarts after a crash per app run (like pty_host.rs `MAX_RESTARTS`); only on demand.
const MAX_RESTARTS: u32 = 5;

#[derive(Clone, PartialEq, Debug)]
enum Stage {
	Starting,
	IpcReady,
	Ready,
	Failed(String),
}

/// What a message the shared process posted to its parent means for `Stage` (`None`: only logged).
fn stage_of(frame: &[u8]) -> Option<Stage> {
	let data = serde_json::from_slice::<Value>(frame).ok()?.get("data")?.clone();
	match data.as_str() {
		Some(IPC_READY) => Some(Stage::IpcReady),
		Some(INIT_DONE) => Some(Stage::Ready),
		_ => data.get("error").and_then(Value::as_str).map(|e| Stage::Failed(e.to_owned())),
	}
}

/// `ISharedProcessConfiguration` (platform/sharedProcess/node/sharedProcess.ts).
fn configuration(main: &Main) -> Value {
	json!({
		"machineId": main.machine_id,
		"sqmId": "",
		"devDeviceId": main.machine_id,
		"args": { "_": [], "user-data-dir": main.user_data_dir, "logsPath": main.logs_path },
		"logLevel": 3, // LogLevel.Info
		"loggers": [],
		"profiles": { "home": crate::window_config::file_uri(&main.user_data_dir.join("User/profiles")), "all": [main.profile()] },
	})
}

/// The running child and its parent port. Dropping it kills the child.
struct Running {
	parent: Port,
	child: Mutex<Child>,
	stage: watch::Receiver<Stage>,
}

impl Running {
	fn kill(&self) {
		let mut child = self.child.lock().unwrap();
		let _ = child.kill();
		let _ = child.wait();
	}
}

impl Drop for Running {
	fn drop(&mut self) {
		self.kill();
	}
}

/// Waits until the stage is Ready; Failed, a closed channel and the timeout are errors.
async fn wait_ready(mut stage: watch::Receiver<Stage>, timeout: Duration) -> Result<(), String> {
	let stage = tokio::time::timeout(timeout, stage.wait_for(|s| matches!(s, Stage::Ready | Stage::Failed(_))))
		.await
		.map_err(|_| format!("The shared process was not ready after {} s", timeout.as_secs_f32()))?
		.map_err(|_| "The shared process exited".to_owned())?
		.clone();
	match stage {
		Stage::Failed(e) => Err(format!("The shared process failed: {e}")),
		_ => Ok(()),
	}
}

#[derive(Default)]
struct Slot {
	running: Option<Arc<Running>>,
	restarts: u32,
}

#[derive(Default)]
pub struct SharedProcess(Mutex<Slot>);

impl SharedProcess {
	/// Starts the shared process on the first call (upstream: when the first window asks), and
	/// again on a request after it crashed (at most `MAX_RESTARTS` times).
	fn running(&self, start: impl FnOnce() -> std::io::Result<Arc<Running>>) -> Result<Arc<Running>, String> {
		let mut slot = self.0.lock().unwrap();
		if let Some(r) = &slot.running {
			if !matches!(*r.stage.borrow(), Stage::Failed(_)) {
				return Ok(r.clone());
			}
			slot.restarts += 1;
		}
		if slot.restarts > MAX_RESTARTS {
			return Err("The shared process kept crashing and was not restarted".into());
		}
		let r = start().map_err(|e| format!("Cannot start the shared process: {e}"))?;
		slot.running = Some(r.clone());
		Ok(r)
	}

	/// The window asked (`vscode:createSharedProcess...Connection`, `nonce`) for a port: starts the
	/// process if needed, waits until it is ready, then hands it the socket of the port the
	/// window's preload opened (message_port.rs), with `response` as payload like upstream.
	async fn connect_window(&self, app: &AppHandle, label: &str, nonce: &str, response: &str) -> Result<(), String> {
		let running = self.running(|| start(app))?;
		// Claim first: an unclaimed port is dropped after 60 s, and starting can take longer.
		let port = app.state::<Arc<Ports>>().claim(label, nonce).await.ok_or("the window never opened its port")?;
		if let Err(e) = wait_ready(running.stage.clone(), READY_TIMEOUT).await {
			// Stuck before initDone (neither Ready nor Failed): drop it so the next request restarts it.
			if !matches!(*running.stage.borrow(), Stage::Ready | Stage::Failed(_)) {
				let mut slot = self.0.lock().unwrap();
				if slot.running.as_ref().is_some_and(|r| Arc::ptr_eq(r, &running)) {
					slot.running = None;
					slot.restarts += 1;
				}
			}
			return Err(e);
		}
		running.parent.send(port_message(response.into(), &port)).map_err(|e| e.to_string())?;
		eprintln!("Tenacity: shared process connected to {label} ({response})");
		Ok(())
	}
}

/// A window's `ipcRenderer.send(<request channel>, nonce)`; `response` is that channel's `response_channel`.
pub fn request(app: &AppHandle, label: &str, response: &'static str, args: &[Value]) {
	// Trust boundary: the nonce only names the window's own port entry.
	let Some(nonce) = args.first().and_then(Value::as_str).filter(|n| valid_nonce(n)) else {
		return eprintln!("Tenacity: bad shared process request for '{response}' {args:?}");
	};
	let (app, label, nonce) = (app.clone(), label.to_owned(), nonce.to_owned());
	tauri::async_runtime::spawn(async move {
		if let Err(e) = app.state::<SharedProcess>().connect_window(&app, &label, &nonce, response).await {
			eprintln!("Tenacity: shared process connection for {label} failed: {e}");
		}
	});
}

fn start(app: &AppHandle) -> std::io::Result<Arc<Running>> {
	let main = app.state::<Main>();
	let (parent, from_child) = message_port::open(&main.user_data_dir)?;
	let mut cmd = Command::new(node_path());
	cmd.arg(main.app_root.join("out/bootstrap-fork.js"))
		.arg("--type=shared-process")
		.env("VSCODE_ESM_ENTRYPOINT", "vs/code/electron-utility/sharedProcess/sharedProcessMain")
		.env(PARENT_PORT_ENV, parent.path());
	let child = spawn_host(&mut cmd, "sharedProcess")?;
	// The first message must be the configuration (sharedProcessMain waits for it).
	parent.send(json!({ "data": configuration(&main) }).to_string().into_bytes())?;

	let (stage_tx, stage) = watch::channel(Stage::Starting);
	let running = Arc::new(Running { parent, child: Mutex::new(child), stage });
	let app = app.clone();
	let weak = Arc::downgrade(&running);
	std::thread::spawn(move || {
		let mut failed = false;
		for frame in from_child {
			match stage_of(&frame) {
				Some(Stage::IpcReady) => {
					let _ = stage_tx.send(Stage::IpcReady);
					if let Some(r) = weak.upgrade()
						&& let Err(e) = serve_main(&app, &r)
					{
						// Windows waiting for Ready get this error instead of hanging.
						failed = true;
						let _ = stage_tx.send(Stage::Failed(e));
					}
				}
				Some(stage) if !failed => {
					let _ = stage_tx.send(stage);
				}
				Some(_) => {}
				None => eprintln!("[sharedProcess] {}", String::from_utf8_lossy(&frame)),
			}
		}
		// The parent port closed: the shared process is gone.
		let _ = stage_tx.send(Stage::Failed("the process exited".into()));
		// Reap the crashed child now, not at the next request or quit.
		if let Some(r) = weak.upgrade() {
			r.kill();
		}
	});
	Ok(running)
}

/// Upstream `sharedProcessClient`: the main process connects as client `main` and registers the
/// channels the shared process calls through `mainProcessService`.
fn serve_main(app: &AppHandle, running: &Running) -> Result<(), String> {
	let main = app.state::<Main>();
	let failed = |e| format!("cannot connect as main: {e}");
	let (port, frames) = message_port::open(&main.user_data_dir).map_err(failed)?;
	running.parent.send(port_message(Value::Null, &port)).map_err(failed)?;
	let port = Arc::new(port);
	// An IPC client sends its context first; `ChannelServer::new` then sends its Initialize.
	let mut ctx = Vec::new();
	vscode_ipc::Value::String("main".into()).encode(&mut ctx);
	let _ = port.send(ctx);
	let tauri::async_runtime::RuntimeHandle::Tokio(runtime) = tauri::async_runtime::handle();
	let sink = port.clone();
	let server = vscode_ipc::ChannelServer::new("main", runtime, move |bytes| {
		let _ = sink.send(bytes);
	});
	server.register("logger", Arc::new(super::logger::Channel::default()));
	server.register("storage", Arc::new(super::storage::Channel::new(&main.user_data_dir, &main.shared_data_dir())));
	server.register("userDataProfiles", Arc::new(super::profiles::Channel::new(main.profile())));
	server.register("localFilesystem", Arc::new(super::files::Channel::default()));
	server.register("nativeHost", Arc::new(super::native_host::Channel(app.state::<Arc<super::native_host::NativeHost>>().inner().clone())));
	std::thread::spawn(move || {
		for frame in frames {
			if let Err(e) = server.handle(&frame) {
				eprintln!("[sharedProcess] bad frame from the shared process: {e:?}");
			}
		}
		drop(port);
	});
	Ok(())
}

#[cfg(test)]
mod tests {
	use super::*;

	#[test]
	fn only_the_two_connection_requests_have_a_response() {
		assert_eq!(response_channel("vscode:createSharedProcessChannelConnection"), Some("vscode:createSharedProcessChannelConnectionResult"));
		assert_eq!(response_channel("vscode:createSharedProcessRawConnection"), Some("vscode:createSharedProcessRawConnectionResult"));
		assert_eq!(response_channel("vscode:other"), None);
	}

	#[test]
	fn lifecycle_messages_map_to_stages() {
		let frame = |data: Value| json!({ "data": data }).to_string().into_bytes();
		assert_eq!(stage_of(&frame(json!(IPC_READY))), Some(Stage::IpcReady));
		assert_eq!(stage_of(&frame(json!(INIT_DONE))), Some(Stage::Ready));
		assert_eq!(stage_of(&frame(json!({ "error": "boom" }))), Some(Stage::Failed("boom".into())));
		assert_eq!(stage_of(&frame(json!({ "warning": "slow" }))), None);
		assert_eq!(stage_of(b"not json"), None);
	}

	#[tokio::test]
	async fn wait_ready_times_out_when_never_ready() {
		let (tx, rx) = watch::channel(Stage::IpcReady);
		let timeout = Duration::from_millis(50);
		assert!(wait_ready(rx.clone(), timeout).await.unwrap_err().contains("not ready"));
		tx.send(Stage::Ready).unwrap();
		assert!(wait_ready(rx.clone(), timeout).await.is_ok());
		tx.send(Stage::Failed("boom".into())).unwrap();
		assert!(wait_ready(rx, timeout).await.unwrap_err().contains("boom"));
	}

	#[test]
	fn restarts_are_capped() {
		let dir = std::env::temp_dir().join(format!("tn-shared-{}", std::process::id()));
		let crashed = || {
			let (parent, _) = message_port::open(&dir)?;
			let child = Mutex::new(Command::new("true").spawn()?);
			Ok(Arc::new(Running { parent, child, stage: watch::channel(Stage::Failed("boom".into())).1 }))
		};
		let shared = SharedProcess::default();
		for _ in 0..=MAX_RESTARTS {
			assert!(shared.running(crashed).is_ok());
		}
		assert!(shared.running(|| panic!("must not start again")).err().unwrap().contains("kept crashing"));
		let _ = std::fs::remove_dir_all(dir);
	}
}
