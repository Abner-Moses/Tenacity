//! `nativeHost` channel. Port of the parts of `NativeHostMainService`
//! (`platform/native/electron-main/nativeHostMainService.ts`) that kept features call.
//!
//! The client is `ProxyChannel.toService(channel, { context: windowId })`, so every call's
//! arguments are `[windowId, ...args]` and every event is `listen(<property name>)`.
//! Methods not listed in `handle` fail with `NotImplemented`, so the tracer shows what to port next.
//! macOS only for now (pbcopy/pbpaste, `open`).

use std::collections::HashMap;
use std::path::Path;
use std::sync::{Arc, Mutex};

use futures::channel::mpsc::{UnboundedSender, unbounded};
use futures::future::{BoxFuture, FutureExt};
use futures::stream::StreamExt;
use serde_json::{Value as Json, json};
use tauri::{AppHandle, Manager, WebviewWindow, WindowEvent};
use vscode_ipc::{CallError, EventStream, ServerChannel, Value};

use super::failed;

mod clipboard;
mod dialogs;
mod open;
mod shell_command;

pub use super::lifecycle::relaunch;
pub(crate) use open::{ipaths_event, open_files_event, open_in};

/// Every event of `INativeHostService`. The window-related ones fire from Tauri window events
/// (`on_window_event`); the rest (power, display, OS) never fire yet.
const EVENTS: &[&str] = &[
	"onDidOpenMainWindow",
	"onDidMaximizeWindow",
	"onDidUnmaximizeWindow",
	"onDidFocusMainWindow",
	"onDidBlurMainWindow",
	"onDidChangeWindowFullScreen",
	"onDidChangeWindowAlwaysOnTop",
	"onDidFocusMainOrAuxiliaryWindow",
	"onDidBlurMainOrAuxiliaryWindow",
	"onDidChangeDisplay",
	"onDidChangeGPUCompositing",
	"onDidSuspendOS",
	"onDidResumeOS",
	"onDidChangeOnBatteryPower",
	"onDidChangeThermalState",
	"onDidChangeSpeedLimit",
	"onWillShutdownOS",
	"onDidLockScreen",
	"onDidUnlockScreen",
	"onDidChangeColorScheme",
	"onDidChangePassword",
	"onDidTriggerWindowSystemContextMenu",
	"onDidProgressZipFile",
];

pub struct NativeHost {
	app: AppHandle,
	listeners: Mutex<HashMap<&'static str, Vec<UnboundedSender<Value>>>>,
	/// Last known (maximized, fullscreen) per window label, to turn `Resized` into maximize / full-screen events.
	state: Mutex<HashMap<String, (bool, bool)>>,
	/// shortcut: custom clipboard formats (e.g. the explorer's copied-files list) and the macOS
	/// find pasteboard are kept in memory, so they don't reach other apps.
	buffers: Mutex<HashMap<String, Vec<u8>>>,
	/// Last system theme fired; Tauri raises `ThemeChanged` once per window, upstream fires once.
	theme: Mutex<Option<tauri::Theme>>,
}

impl NativeHost {
	pub fn new(app: AppHandle) -> Arc<Self> {
		Arc::new(Self { app, listeners: Mutex::default(), state: Mutex::default(), buffers: Mutex::default(), theme: Mutex::default() })
	}

	/// Sends an event to every window's listeners; like upstream, window events carry the window id
	/// and each workbench filters by its own.
	pub(crate) fn fire(&self, event: &str, payload: Json) {
		if let Some(senders) = self.listeners.lock().unwrap().get_mut(event) {
			senders.retain(|tx| tx.unbounded_send(Value::from_json(payload.clone())).is_ok());
		}
	}

	/// Called from the Tauri window event loop (`lib.rs`), before `Destroyed` drops the window from the registry.
	pub fn on_window_event(&self, window: &tauri::Window, event: &WindowEvent) {
		if let WindowEvent::ThemeChanged(theme) = event {
			if self.theme.lock().unwrap().replace(*theme) != Some(*theme) {
				self.fire("onDidChangeColorScheme", color_scheme(*theme));
			}
			return;
		}
		let Some(id) = self.app.state::<crate::ipc::Windows>().id(window.label()) else { return };
		let events = match event {
			WindowEvent::Focused(true) => vec![("onDidFocusMainWindow", json!(id)), ("onDidFocusMainOrAuxiliaryWindow", json!(id))],
			WindowEvent::Focused(false) => vec![("onDidBlurMainWindow", json!(id)), ("onDidBlurMainOrAuxiliaryWindow", json!(id))],
			WindowEvent::Resized(_) => {
				let now = (window.is_maximized().unwrap_or(false), window.is_fullscreen().unwrap_or(false));
				let before = self.state.lock().unwrap().insert(window.label().to_owned(), now).unwrap_or_default();
				resize_events(id, before, now)
			}
			WindowEvent::Destroyed => {
				self.state.lock().unwrap().remove(window.label());
				vec![]
			}
			_ => vec![],
		};
		for (name, payload) in events {
			self.fire(name, payload);
		}
	}

	/// The window with this id (the ProxyChannel context, `args[0]`).
	fn window(&self, id: &Json) -> Result<WebviewWindow, CallError> {
		let label = id.as_u64().and_then(|id| self.app.state::<crate::ipc::Windows>().label(id as u32));
		label.and_then(|l| self.app.get_webview_window(&l)).ok_or_else(|| CallError::message("The window is gone"))
	}

	fn handle(&self, command: &str, args: &[Json]) -> Result<Json, CallError> {
		// `args[0]` is the window id (ProxyChannel context); method arguments start at 1.
		let arg = |i: usize| args.get(i).cloned().unwrap_or(Json::Null);
		let str_arg = |i: usize| arg(i).as_str().unwrap_or_default().to_owned();
		let window = || self.window(&arg(0));
		let windows = self.app.state::<crate::ipc::Windows>();
		let opened = || windows.labels().into_iter().filter_map(|l| Some((windows.id(&l)?, self.app.get_webview_window(&l)?)));
		Ok(match command {
			// Windows
			"getWindowCount" => json!(windows.count()),
			// shortcut: dirty is always false until setDocumentEdited is ported (W29).
			"getWindows" => Json::Array(opened().map(|(id, w)| json!({ "id": id, "workspace": windows.folder(w.label()).and_then(|f| crate::window_config::workspace(&f)), "title": w.title().unwrap_or_default(), "dirty": false })).collect()),
			"getActiveWindowId" => opened().find(|(_, w)| w.is_focused().unwrap_or(false)).map_or(Json::Null, |(id, _)| json!(id)),
			"openWindow" => none(open::open_window(&self.app, &window()?, args)?),
			"isFullScreen" => json!(window()?.is_fullscreen().map_err(failed)?),
			"toggleFullScreen" => {
				let w = window()?;
				w.set_fullscreen(!w.is_fullscreen().map_err(failed)?).map_err(failed)?;
				Json::Null
			}
			"isMaximized" => json!(window()?.is_maximized().map_err(failed)?),
			"maximizeWindow" => none(window()?.maximize().map_err(failed)?),
			"unmaximizeWindow" => none(window()?.unmaximize().map_err(failed)?),
			"minimizeWindow" => none(window()?.minimize().map_err(failed)?),
			"focusWindow" | "moveWindowTop" => none(window()?.set_focus().map_err(failed)?),
			"isWindowAlwaysOnTop" => json!(window()?.is_always_on_top().map_err(failed)?),
			"toggleWindowAlwaysOnTop" | "setWindowAlwaysOnTop" => {
				let w = window()?;
				let on = if command == "toggleWindowAlwaysOnTop" { !w.is_always_on_top().map_err(failed)? } else { arg(1).as_bool().unwrap_or(false) };
				w.set_always_on_top(on).map_err(failed)?;
				self.fire("onDidChangeWindowAlwaysOnTop", json!({ "windowId": arg(0), "alwaysOnTop": on }));
				Json::Null
			}
			"setMinimumSize" => {
				let size = match (arg(1).as_f64(), arg(2).as_f64()) {
					(Some(w), Some(h)) => Some(tauri::LogicalSize::new(w, h)),
					_ => None,
				};
				none(window()?.set_min_size(size).map_err(failed)?)
			}
			"getCursorScreenPoint" => {
				let w = window()?;
				let scale = w.scale_factor().map_err(failed)?;
				let p = w.cursor_position().map_err(failed)?.to_logical::<f64>(scale);
				let display = w.current_monitor().map_err(failed)?.map(|m| {
					let (pos, size) = (m.position().to_logical::<f64>(scale), m.size().to_logical::<f64>(scale));
					json!({ "x": pos.x, "y": pos.y, "width": size.width, "height": size.height })
				});
				json!({ "point": { "x": p.x, "y": p.y }, "display": display, "workArea": display })
			}
			"closeWindow" => none(window()?.close().map_err(failed)?),
			"reload" => {
				let label = window()?.label().to_owned();
				super::lifecycle::start(&self.app, super::lifecycle::Reason::Reload, Some(label.clone()), move |app| super::lifecycle::reload_window(app, &label));
				Json::Null
			}
			"quit" => {
				self.app.exit(0);
				Json::Null
			}
			// Upstream's `exit` never asks the workbench.
			"exit" => {
				super::lifecycle::allow_exit(&self.app);
				self.app.exit(arg(1).as_i64().unwrap_or(0) as i32);
				Json::Null
			}
			"relaunch" => {
				relaunch(&self.app);
				Json::Null
			}
			"openDevTools" | "toggleDevTools" => {
				// shortcut: devtools exist only in debug builds (Tauri's `devtools` feature uses a private macOS API); release is a no-op.
				#[cfg(debug_assertions)]
				{
					let w = window()?;
					if command == "toggleDevTools" && w.is_devtools_open() { w.close_devtools() } else { w.open_devtools() }
				}
				Json::Null
			}
			// shortcut: no-ops until the feature behind them is ported (custom title bar controls,
			// macOS proxy icon / edited dot).
			"notifyReady" => {
				self.app.state::<super::lifecycle::Lifecycle>().set_ready(window()?.label(), true);
				Json::Null
			}
			"setDocumentEdited" | "updateWindowControls" | "setRepresentedFilename" => Json::Null,
			"saveWindowSplash" => {
				self.app.state::<crate::window_config::Main>().save_background(arg(1)["colorInfo"]["background"].as_str().unwrap_or_default());
				Json::Null
			}

			// shortcut: macOS only, WKWebView always composites on the GPU.
			"isGPUCompositingEnabled" => json!(true),
			// shortcut: no OS-global shortcuts registered, so none can fail; wire to a Tauri global-shortcut plugin if the feature is needed.
			"syncSystemWideKeybindings" => json!({ "failed": [] }),
			// shortcut: no Touch Bar support, add NSTouchBar bindings if wanted.
			// clearToasts: no native toasts are ever shown, so nothing to clear.
			"updateTouchBar" | "clearToasts" => Json::Null,

			// OS
			"getOSProperties" => {
				let (release, _) = crate::window_config::uname();
				json!({ "type": "Darwin", "release": release, "arch": crate::node_arch(), "platform": "darwin", "cpus": [] })
			}
			// shortcut: only diagnostics / issue reporting read these, and both are stripped.
			"getOSStatistics" => json!({ "totalmem": 0, "freemem": 0, "loadavg": [0, 0, 0] }),
			"getOSVirtualMachineHint" => json!(0),
			"getOSColorScheme" => color_scheme(window()?.theme().map_err(failed)?),
			"isAdmin" | "isRunningUnderARM64Translation" | "isOnBatteryPower" | "isPowerSaveBlockerStarted" => json!(false),
			"getSystemIdleState" => json!("unknown"),
			"getSystemIdleTime" => json!(0),
			"getCurrentThermalState" => json!("unknown"),
			"getProcessId" => json!(std::process::id()),

			// Dialogs (tauri-plugin-dialog)
			"showMessageBox" => dialogs::show_message_box(&self.app, &window()?, &arg(1))?,
			"showOpenDialog" => {
				let options = arg(1);
				let properties: Vec<&str> = options["properties"].as_array().into_iter().flatten().filter_map(Json::as_str).collect();
				// shortcut: tauri-plugin-dialog can't pick files and folders in one panel; files win.
				let folders = properties.contains(&"openDirectory") && !properties.contains(&"openFile");
				let paths = dialogs::pick(&self.app, &window()?, &options, folders, properties.contains(&"multiSelections"));
				json!({ "canceled": paths.is_empty(), "filePaths": paths })
			}
			"showSaveDialog" => {
				let path = dialogs::file_dialog(&self.app, &window()?, &arg(1)).blocking_save_file().and_then(|p| p.into_path().ok());
				json!({ "canceled": path.is_none(), "filePath": path.unwrap_or_default() })
			}
			"pickFileFolderAndOpen" | "pickFileAndOpen" => open::pick_and_open(&self.app, &window()?, &arg(1), false, true, None)?,
			"pickFolderAndOpen" => open::pick_and_open(&self.app, &window()?, &arg(1), true, false, None)?,
			"pickWorkspaceAndOpen" => open::pick_and_open(&self.app, &window()?, &arg(1), false, false, Some("code-workspace"))?,

			// Shell (macOS `open`)
			// Like Electron's shell.openExternal, only a URL (with a scheme) opens; a parsed URL never starts with `-`.
			"openExternal" => {
				let url = tauri::Url::parse(&str_arg(1)).map_err(failed)?;
				json!(std::process::Command::new("open").arg("--").arg(url.as_str()).status().is_ok_and(|s| s.success()))
			}
			"showItemInFolder" => {
				let path = str_arg(1);
				if !Path::new(&path).is_absolute() {
					return Err(CallError::message(format!("not an absolute path: {path}")));
				}
				drop(std::process::Command::new("open").arg("-R").arg("--").arg(path).status());
				Json::Null
			}

			// Clipboard: macOS pasteboard via pbcopy/pbpaste. shortcut: plain text only.
			"readClipboardText" => json!(clipboard::pbpaste()),
			"writeClipboardText" => none(clipboard::pbcopy(&str_arg(1))?),
			"triggerPaste" => none(self.app.run_on_main_thread(clipboard::trigger_paste).map_err(failed)?),
			"readClipboardFindText" => json!(String::from_utf8_lossy(self.buffers.lock().unwrap().get(FIND).map_or(&[][..], |b| b))),
			"writeClipboardFindText" => {
				drop(self.buffers.lock().unwrap().insert(FIND.into(), str_arg(1).into_bytes()));
				Json::Null
			}
			"hasClipboard" => json!(self.buffers.lock().unwrap().contains_key(&str_arg(1))),

			// Network
			"resolveProxy" | "lookupAuthorization" => Json::Null,
			// shortcut: no extra system certificates; Node processes use Node's bundled CA list.
			"loadCertificates" => json!([]),
			"findFreePort" => json!(find_free_port(arg(1).as_u64().unwrap_or(0) as u16, arg(2).as_u64().unwrap_or(0), arg(4).as_u64().unwrap_or(1).max(1))),

			// shortcut: macOS only, the `tenacity` command symlink in /usr/local/bin.
			"installShellCommand" => none(shell_command::install(&self.app, &window()?)?),
			"uninstallShellCommand" => none(shell_command::uninstall(&self.app, &window()?)?),

			_ => return Err(CallError::not_implemented("nativeHost", command)),
		})
	}
}

/// Key of the in-memory macOS find pasteboard in `buffers`.
const FIND: &str = "\0find";

/// The channel registered per window; all windows share one `NativeHost`.
pub struct Channel(pub Arc<NativeHost>);

impl ServerChannel for Channel {
	fn call(&self, _ctx: &str, command: &str, arg: Value) -> BoxFuture<'static, Result<Value, CallError>> {
		let (host, command) = (self.0.clone(), command.to_owned());
		async move {
			let mut items = match arg {
				Value::Array(items) => items,
				other => vec![other],
			};
			// Buffers travel as VSBuffer, not JSON, so they're handled before converting.
			let format = items.get(1).and_then(Value::as_str).unwrap_or_default().to_owned();
			match command.as_str() {
				"readClipboardBuffer" => return Ok(Value::VSBuffer(host.buffers.lock().unwrap().get(&format).cloned().unwrap_or_default())),
				"writeClipboardBuffer" => {
					let bytes = match items.get_mut(2).map(|v| std::mem::replace(v, Value::Undefined)) {
						Some(Value::VSBuffer(b) | Value::Buffer(b)) => b,
						_ => Vec::new(),
					};
					host.buffers.lock().unwrap().insert(format, bytes);
					return Ok(Value::Undefined);
				}
				// The window's NSView pointer as bytes, like Electron's getNativeWindowHandle on macOS.
				"getNativeWindowHandle" => {
					let window = host.window(&items.first().cloned().map_or(Json::Null, Value::into_json));
					// Window getters wait for the main thread: stay off it.
					let view = tauri::async_runtime::spawn_blocking(move || window.ok().and_then(|w| w.ns_view().ok()).map(|v| v as usize)).await.ok().flatten();
					return Ok(view.map_or(Value::Undefined, |v| Value::VSBuffer(v.to_ne_bytes().to_vec())));
				}
				_ => {}
			}
			let args: Vec<Json> = items.into_iter().map(Value::into_json).collect();
			// Window getters wait for the main thread, and `vscode_message` runs on it: stay off it.
			super::blocking(move || host.handle(&command, &args)).await.map(|json| if json.is_null() { Value::Undefined } else { Value::from_json(json) })
		}
		.boxed()
	}

	fn listen(&self, _ctx: &str, event: &str, _arg: Value) -> Result<EventStream, CallError> {
		let event = EVENTS.iter().find(|e| **e == event).ok_or_else(|| CallError::message(format!("Unknown event: {event}")))?;
		let (tx, rx) = unbounded();
		self.0.listeners.lock().unwrap().entry(event).or_default().push(tx);
		Ok(rx.boxed())
	}
}

/// Maximize / full-screen events for a window whose (maximized, fullscreen) went from `before` to `now`.
fn resize_events(id: u32, before: (bool, bool), now: (bool, bool)) -> Vec<(&'static str, Json)> {
	let mut events = vec![];
	if now.0 != before.0 {
		events.push((if now.0 { "onDidMaximizeWindow" } else { "onDidUnmaximizeWindow" }, json!(id)));
	}
	if now.1 != before.1 {
		events.push(("onDidChangeWindowFullScreen", json!({ "windowId": id, "fullscreen": now.1 })));
	}
	events
}

/// For commands that return nothing (`undefined` on the TS side).
fn none(_: ()) -> Json {
	Json::Null
}

fn color_scheme(theme: tauri::Theme) -> Json {
	// shortcut: macOS "Increase contrast" isn't detected; highContrast is always false.
	json!({ "dark": theme == tauri::Theme::Dark, "highContrast": false })
}

/// Port of `findFreePort` (`base/node/ports.ts`): the first port from `start` (stepping by
/// `stride`) that can be bound on localhost, or 0 after `give_up_after` tries.
fn find_free_port(start: u16, give_up_after: u64, stride: u64) -> u16 {
	(0..give_up_after)
		.map(|i| start as u64 + i * stride)
		.take_while(|p| *p <= u16::MAX as u64)
		.map(|p| p as u16)
		.find(|p| std::net::TcpListener::bind(("127.0.0.1", *p)).is_ok())
		.unwrap_or(0)
}

#[cfg(test)]
mod tests {
	use super::*;

	#[test]
	fn find_free_port_skips_a_busy_port() {
		let busy = std::net::TcpListener::bind(("127.0.0.1", 0)).unwrap();
		let port = busy.local_addr().unwrap().port();
		assert_ne!(find_free_port(port, 10, 1), port);
		assert_eq!(find_free_port(port, 1, 1), 0, "gives up after the allowed tries");
	}

	#[test]
	fn resize_events_carry_the_window_id() {
		assert!(resize_events(2, (false, false), (false, false)).is_empty());
		assert_eq!(resize_events(2, (false, false), (true, false)), vec![("onDidMaximizeWindow", json!(2))]);
		assert_eq!(resize_events(3, (true, false), (false, true)), vec![("onDidUnmaximizeWindow", json!(3)), ("onDidChangeWindowFullScreen", json!({ "windowId": 3, "fullscreen": true }))]);
	}
}
