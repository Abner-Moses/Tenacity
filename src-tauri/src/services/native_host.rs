//! `nativeHost` channel. Port of the parts of `NativeHostMainService`
//! (`platform/native/electron-main/nativeHostMainService.ts`) that kept features call.
//!
//! The client is `ProxyChannel.toService(channel, { context: windowId })`, so every call's
//! arguments are `[windowId, ...args]` and every event is `listen(<property name>)`.
//! Methods not listed in `handle` fail with `NotImplemented`, so the tracer shows what to port next.
//! macOS only for now (pbcopy/pbpaste, `open`).

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use futures::channel::mpsc::{UnboundedSender, unbounded};
use futures::future::{BoxFuture, FutureExt};
use futures::stream::StreamExt;
use serde_json::{Value as Json, json};
use tauri::{AppHandle, Manager, WebviewWindow, WindowEvent};
use tauri_plugin_dialog::{DialogExt, FileDialogBuilder, MessageDialogButtons, MessageDialogKind, MessageDialogResult};
use vscode_ipc::{CallError, EventStream, ServerChannel, Value};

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

	fn show_message_box(&self, parent: &WebviewWindow, options: &Json) -> Result<Json, CallError> {
		let labels: Vec<String> = options["buttons"].as_array().into_iter().flatten().filter_map(|b| b.as_str().map(str::to_owned)).collect();
		let cancel_id = options["cancelId"].as_u64().map(|i| i as usize);
		let (buttons, shown, picked) = message_buttons(&labels, cancel_id);
		let kind = match options["type"].as_str() {
			Some("warning") => MessageDialogKind::Warning,
			Some("error") => MessageDialogKind::Error,
			_ => MessageDialogKind::Info,
		};
		let text = match options["detail"].as_str().filter(|d| !d.is_empty()) {
			Some(detail) => format!("{}\n\n{detail}", options["message"].as_str().unwrap_or_default()),
			None => options["message"].as_str().unwrap_or_default().to_owned(),
		};
		let mut dialog = self.app.dialog().message(text).kind(kind).buttons(buttons);
		if let Some(title) = options["title"].as_str() {
			dialog = dialog.title(title);
		}
		let result = dialog.parent(parent).blocking_show_with_result();
		// shortcut: no checkbox in tauri-plugin-dialog; checkboxChecked is always false.
		Ok(json!({ "response": answer_index(&shown, &picked, &result, cancel_id), "checkboxChecked": false }))
	}

	/// A configured file dialog from `defaultPath`, `title` and `filters` of the Electron options.
	fn file_dialog(&self, parent: &WebviewWindow, options: &Json) -> FileDialogBuilder<tauri::Wry> {
		let mut dialog = self.app.dialog().file().set_parent(parent);
		if let Some(title) = options["title"].as_str() {
			dialog = dialog.set_title(title);
		}
		if let Some(default) = options["defaultPath"].as_str().map(Path::new) {
			if default.is_dir() {
				dialog = dialog.set_directory(default);
			} else {
				if let Some(parent) = default.parent() {
					dialog = dialog.set_directory(parent);
				}
				if let Some(name) = default.file_name() {
					dialog = dialog.set_file_name(name.to_string_lossy());
				}
			}
		}
		let filters: Vec<(&str, Vec<&str>)> = options["filters"].as_array().into_iter().flatten()
			.map(|f| (f["name"].as_str().unwrap_or_default(), f["extensions"].as_array().into_iter().flatten().filter_map(Json::as_str).collect()))
			.collect();
		// Electron treats `*` as "any type"; the plugin has no such filter, so none means any.
		if !filters.iter().any(|(_, exts)| exts.contains(&"*")) {
			for (name, extensions) in &filters {
				dialog = dialog.add_filter(*name, extensions);
			}
		}
		dialog
	}

	fn pick(&self, parent: &WebviewWindow, options: &Json, folders: bool, multiple: bool) -> Vec<PathBuf> {
		let dialog = self.file_dialog(parent, options);
		let picked = match (folders, multiple) {
			(true, true) => dialog.blocking_pick_folders(),
			(true, false) => dialog.blocking_pick_folder().map(|p| vec![p]),
			(false, true) => dialog.blocking_pick_files(),
			(false, false) => dialog.blocking_pick_file().map(|p| vec![p]),
		};
		picked.into_iter().flatten().filter_map(|p| p.into_path().ok()).collect()
	}

	/// `pick*AndOpen`: pick, then open what was picked in this window like `doOpenPicked`.
	fn pick_and_open(&self, window: &WebviewWindow, options: &Json, folders: bool, multiple: bool, extension: Option<&str>) -> Result<Json, CallError> {
		let mut options = options.clone();
		if options["title"].as_str().is_none() {
			options["title"] = json!(match (folders, extension, multiple) {
				(_, Some(_), _) => "Open Workspace from File",
				(true, ..) => "Open Folder",
				(_, _, true) => "Open",
				_ => "Open File",
			});
		}
		if let Some(ext) = extension {
			options["filters"] = json!([{ "name": "Workspace", "extensions": [ext] }]);
		}
		let paths = self.pick(window, &options, folders, multiple);
		if paths.is_empty() {
			return Ok(Json::Null);
		}
		// Like upstream's `doOpenPicked`: a folder or workspace replaces this window's unless `forceNewWindow`.
		if folders || extension.is_some() {
			let folder = paths.into_iter().next().unwrap();
			let reuse = options["forceNewWindow"].as_bool() != Some(true);
			self.open_in(window.label(), folder, reuse).map_err(|e| CallError::message(e.to_string()))?;
		} else {
			self.app.state::<crate::ipc::Windows>().send_to(window.label(), &open_files_event(&paths));
		}
		Ok(Json::Null)
	}

	/// Replace the window's folder / workspace (`None`: empty window) and reload it, unless the workbench vetoes.
	pub(crate) fn open_workspace(&self, label: &str, folder: Option<PathBuf>) {
		let label = label.to_owned();
		super::lifecycle::start(&self.app, super::lifecycle::Reason::Load, Some(label.clone()), move |app| {
			app.state::<crate::ipc::Windows>().set_folder(&label, folder);
			super::lifecycle::reload_window(app, &label);
		});
	}

	/// Upstream `windowsMainService.open`: a window that already has `folder` is focused (even the calling one);
	/// else `reuse` loads it into window `label`, or a new window opens.
	pub(crate) fn open_in(&self, label: &str, folder: PathBuf, reuse: bool) -> tauri::Result<Open> {
		let open = decide(self.app.state::<crate::ipc::Windows>().with_folder(&folder), reuse);
		match &open {
			Open::Focus(existing) => crate::focus(&self.app, existing)?,
			Open::Reuse => self.open_workspace(label, Some(folder)),
			Open::New => drop(crate::open_window(&self.app, Some(folder))?),
		}
		Ok(open)
	}

	/// `openWindow`: upstream `windowsMainService.open` for the API context.
	fn open_window(&self, window: &WebviewWindow, args: &[Json]) -> Result<(), CallError> {
		// Upstream opens nothing for an empty `toOpen` list.
		let Some(request) = open_request(args) else { return Ok(()) };
		let err = |e: tauri::Error| CallError::message(e.to_string());
		if request.workspaces.is_empty() && request.files.is_empty() {
			if request.new_window {
				crate::open_window(&self.app, None).map_err(err)?;
			} else {
				self.open_workspace(window.label(), None);
			}
		}
		// Folders already open are focused; the first other one may reuse this window, the rest open new ones.
		let mut reuse = !request.new_window;
		for folder in request.workspaces {
			if !matches!(self.open_in(window.label(), folder, reuse).map_err(err)?, Open::Focus(_)) {
				reuse = false;
			}
		}
		// shortcut: files always open in the calling window (upstream may open them in a new window or the folder's window).
		if !request.files.is_empty() {
			self.app.state::<crate::ipc::Windows>().send_to(window.label(), &open_files_event(&request.files));
		}
		Ok(())
	}

	fn handle(&self, command: &str, args: &[Json]) -> Result<Json, CallError> {
		let err = |e: tauri::Error| CallError::message(e.to_string());
		// `args[0]` is the window id (ProxyChannel context); method arguments start at 1.
		let arg = |i: usize| args.get(i).cloned().unwrap_or(Json::Null);
		let str_arg = |i: usize| arg(i).as_str().unwrap_or_default().to_owned();
		let window = || self.window(&arg(0));
		let windows = self.app.state::<crate::ipc::Windows>();
		let open = || windows.labels().into_iter().filter_map(|l| Some((windows.id(&l)?, self.app.get_webview_window(&l)?)));
		Ok(match command {
			// Windows
			"getWindowCount" => json!(windows.count()),
			// shortcut: dirty is always false until setDocumentEdited is ported (W29).
			"getWindows" => Json::Array(open().map(|(id, w)| json!({ "id": id, "workspace": windows.folder(w.label()).and_then(|f| crate::window_config::workspace(&f)), "title": w.title().unwrap_or_default(), "dirty": false })).collect()),
			"getActiveWindowId" => open().find(|(_, w)| w.is_focused().unwrap_or(false)).map_or(Json::Null, |(id, _)| json!(id)),
			"openWindow" => none(self.open_window(&window()?, args)?),
			"isFullScreen" => json!(window()?.is_fullscreen().map_err(err)?),
			"toggleFullScreen" => {
				let w = window()?;
				w.set_fullscreen(!w.is_fullscreen().map_err(err)?).map_err(err)?;
				Json::Null
			}
			"isMaximized" => json!(window()?.is_maximized().map_err(err)?),
			"maximizeWindow" => none(window()?.maximize().map_err(err)?),
			"unmaximizeWindow" => none(window()?.unmaximize().map_err(err)?),
			"minimizeWindow" => none(window()?.minimize().map_err(err)?),
			"focusWindow" | "moveWindowTop" => none(window()?.set_focus().map_err(err)?),
			"isWindowAlwaysOnTop" => json!(window()?.is_always_on_top().map_err(err)?),
			"toggleWindowAlwaysOnTop" | "setWindowAlwaysOnTop" => {
				let w = window()?;
				let on = if command == "toggleWindowAlwaysOnTop" { !w.is_always_on_top().map_err(err)? } else { arg(1).as_bool().unwrap_or(false) };
				w.set_always_on_top(on).map_err(err)?;
				self.fire("onDidChangeWindowAlwaysOnTop", json!({ "windowId": arg(0), "alwaysOnTop": on }));
				Json::Null
			}
			"setMinimumSize" => {
				let size = match (arg(1).as_f64(), arg(2).as_f64()) {
					(Some(w), Some(h)) => Some(tauri::LogicalSize::new(w, h)),
					_ => None,
				};
				none(window()?.set_min_size(size).map_err(err)?)
			}
			"getCursorScreenPoint" => {
				let w = window()?;
				let scale = w.scale_factor().map_err(err)?;
				let p = w.cursor_position().map_err(err)?.to_logical::<f64>(scale);
				let display = w.current_monitor().map_err(err)?.map(|m| {
					let (pos, size) = (m.position().to_logical::<f64>(scale), m.size().to_logical::<f64>(scale));
					json!({ "x": pos.x, "y": pos.y, "width": size.width, "height": size.height })
				});
				json!({ "point": { "x": p.x, "y": p.y }, "display": display, "workArea": display })
			}
			"closeWindow" => none(window()?.close().map_err(err)?),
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
				self.app.state::<super::lifecycle::Lifecycle>().allow_exit();
				self.app.exit(arg(1).as_i64().unwrap_or(0) as i32);
				Json::Null
			}
			"relaunch" => {
				// shortcut: the new process reopens only the calling window's folder; reopening every window comes with restore-windows.
				let folder = windows.folder(window()?.label());
				relaunch(&self.app, folder);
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
			// macOS proxy icon / edited dot, splash cache, background throttling).
			"notifyReady" => {
				self.app.state::<super::lifecycle::Lifecycle>().set_ready(window()?.label(), true);
				Json::Null
			}
			"setDocumentEdited" | "updateWindowControls" | "setRepresentedFilename" | "saveWindowSplash" | "setBackgroundThrottling" => Json::Null,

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
			"getOSColorScheme" => color_scheme(window()?.theme().map_err(err)?),
			"hasWSLFeatureInstalled" | "isAdmin" | "isRunningUnderARM64Translation" | "isOnBatteryPower" | "isPowerSaveBlockerStarted" => json!(false),
			"getSystemIdleState" => json!("unknown"),
			"getSystemIdleTime" => json!(0),
			"getCurrentThermalState" => json!("unknown"),
			"getProcessId" => json!(std::process::id()),
			"killProcess" => {
				let signal = signal_number(&str_arg(2)).ok_or_else(|| CallError::message(format!("Unknown signal: {}", str_arg(2))))?;
				// pid 0 or -1 would signal our own process group or every process of the user.
				let pid = positive_pid(&arg(1)).ok_or_else(|| CallError::message("invalid pid"))?;
				// SAFETY: kill(2) only sends a signal.
				if unsafe { libc::kill(pid, signal) } == -1 {
					return Err(CallError::message(std::io::Error::last_os_error().to_string()));
				}
				Json::Null
			}

			// Dialogs (tauri-plugin-dialog)
			"showMessageBox" => self.show_message_box(&window()?, &arg(1))?,
			"showOpenDialog" => {
				let options = arg(1);
				let properties: Vec<&str> = options["properties"].as_array().into_iter().flatten().filter_map(Json::as_str).collect();
				// shortcut: tauri-plugin-dialog can't pick files and folders in one panel; files win.
				let folders = properties.contains(&"openDirectory") && !properties.contains(&"openFile");
				let paths = self.pick(&window()?, &options, folders, properties.contains(&"multiSelections"));
				json!({ "canceled": paths.is_empty(), "filePaths": paths })
			}
			"showSaveDialog" => {
				let path = self.file_dialog(&window()?, &arg(1)).blocking_save_file().and_then(|p| p.into_path().ok());
				json!({ "canceled": path.is_none(), "filePath": path.unwrap_or_default() })
			}
			"pickFileFolderAndOpen" | "pickFileAndOpen" => self.pick_and_open(&window()?, &arg(1), false, true, None)?,
			"pickFolderAndOpen" => self.pick_and_open(&window()?, &arg(1), true, false, None)?,
			"pickWorkspaceAndOpen" => self.pick_and_open(&window()?, &arg(1), false, false, Some("code-workspace"))?,

			// Shell (macOS `open`)
			// Like Electron's shell.openExternal, only a URL (with a scheme) opens; a parsed URL never starts with `-`.
			"openExternal" => {
				let url = tauri::Url::parse(&str_arg(1)).map_err(|e| CallError::message(e.to_string()))?;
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
			// NSFileManager like Electron's shell.trashItem; the default (Finder via osascript) needs Automation permission.
			"moveItemToTrash" => {
				use trash::macos::{DeleteMethod, TrashContextExtMacos};
				let mut trash = trash::TrashContext::new();
				trash.set_delete_method(DeleteMethod::NsFileManager);
				none(trash.delete(str_arg(1)).map_err(|e| CallError::message(e.to_string()))?)
			}

			// Clipboard: macOS pasteboard via pbcopy/pbpaste. shortcut: plain text only.
			"readClipboardText" => json!(pbpaste()),
			"writeClipboardText" => none(pbcopy(&str_arg(1))?),
			"triggerPaste" => none(self.app.run_on_main_thread(trigger_paste).map_err(err)?),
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
			"installShellCommand" => none(self.install_shell_command(&window()?)?),
			"uninstallShellCommand" => none(self.uninstall_shell_command(&window()?)?),

			_ => return Err(CallError::not_implemented("nativeHost", command)),
		})
	}
}

/// Link target: the packaged `<appRoot>/bin/tenacity`, else the repo copy (dev).
/// Quits through the lifecycle veto (unsaved files can cancel it), then starts a new process on `folder`.
pub fn relaunch(app: &AppHandle, folder: Option<PathBuf>) {
	super::lifecycle::start(app, super::lifecycle::Reason::Quit, None, move |app| {
		// Not `app.restart()`: it reuses the startup argv (reopens the startup folder) and the new
		// process can claim the socket before this one exits. Free the socket, then spawn.
		let main = app.state::<crate::window_config::Main>();
		let _ = std::fs::remove_file(main.user_data_dir.join("tenacity.sock"));
		if let Ok(exe) = std::env::current_exe()
			&& let Err(e) = std::process::Command::new(exe).args(folder).spawn()
		{
			eprintln!("tenacity: relaunch failed: {e}");
		}
		app.state::<super::lifecycle::Lifecycle>().allow_exit();
		app.exit(0)
	});
}

fn shell_command_target(app_root: &Path) -> Option<PathBuf> {
	["bin/tenacity", "resources/darwin/bin/tenacity"].iter().map(|p| app_root.join(p)).find(|p| p.is_file())
}

/// Runs `shell_script` through `osascript` with the macOS administrator prompt.
fn run_as_admin(shell_script: &str) -> bool {
	let apple = format!("do shell script \"{shell_script}\" with administrator privileges");
	std::process::Command::new("osascript").arg("-e").arg(apple).status().is_ok_and(|s| s.success())
}

// shortcut: paths with quotes or backslashes are refused for the admin prompt instead of escaped.
fn safe_for_script(path: &Path) -> bool {
	!path.to_string_lossy().contains(['\'', '"', '\\'])
}

impl NativeHost {
	/// `(source, target)` of the link, like upstream's `getShellCommandLink`.
	fn shell_command_link(&self) -> Result<(PathBuf, PathBuf), CallError> {
		let main = self.app.state::<crate::window_config::Main>();
		let name = main.product["applicationName"].as_str().unwrap_or("tenacity");
		let target = shell_command_target(&main.app_root).ok_or_else(|| CallError::message(format!("Unable to find shell script in '{}'", main.app_root.display())))?;
		Ok((Path::new("/usr/local/bin").join(name), target))
	}

	/// Asks before the admin prompt; Cancel throws upstream's `CancellationError`.
	fn confirm_escalation(&self, parent: &WebviewWindow, what: &str) -> Result<(), CallError> {
		let name = self.app.state::<crate::window_config::Main>().product["nameShort"].as_str().unwrap_or("Tenacity").to_owned();
		let options = json!({ "type": "info", "message": format!("{name} will now prompt with 'osascript' for Administrator privileges to {what} the shell command."), "buttons": ["OK", "Cancel"] });
		if self.show_message_box(parent, &options)?["response"] == 1 { Err(CallError::new("Canceled", "Canceled")) } else { Ok(()) }
	}

	fn install_shell_command(&self, parent: &WebviewWindow) -> Result<(), CallError> {
		let (source, target) = self.shell_command_link()?;
		if std::fs::canonicalize(&source).is_ok_and(|real| Some(real) == std::fs::canonicalize(&target).ok()) {
			return Ok(());
		}
		// Plain symlink first; only a permission error needs the admin prompt (owner, 2026-12-05).
		let plain = std::fs::create_dir_all("/usr/local/bin").and_then(|()| {
			if source.symlink_metadata().is_ok() {
				std::fs::remove_file(&source)?;
			}
			std::os::unix::fs::symlink(&target, &source)
		});
		match plain {
			Ok(()) => Ok(()),
			Err(e) if e.kind() == std::io::ErrorKind::PermissionDenied => {
				let fail = || CallError::message(format!("Unable to install the shell command '{}'.", source.display()));
				if !safe_for_script(&source) || !safe_for_script(&target) {
					return Err(fail());
				}
				self.confirm_escalation(parent, "install")?;
				let script = format!("mkdir -p /usr/local/bin && ln -sf '{}' '{}'", target.display(), source.display());
				if run_as_admin(&script) { Ok(()) } else { Err(fail()) }
			}
			Err(e) => Err(CallError::message(e.to_string())),
		}
	}

	fn uninstall_shell_command(&self, parent: &WebviewWindow) -> Result<(), CallError> {
		let (source, _) = self.shell_command_link()?;
		match std::fs::remove_file(&source) {
			Err(e) if e.kind() == std::io::ErrorKind::PermissionDenied => {
				let fail = || CallError::message(format!("Unable to uninstall the shell command '{}'.", source.display()));
				if !safe_for_script(&source) {
					return Err(fail());
				}
				self.confirm_escalation(parent, "uninstall")?;
				if run_as_admin(&format!("rm '{}'", source.display())) { Ok(()) } else { Err(fail()) }
			}
			Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(()),
			Err(e) => Err(CallError::message(e.to_string())),
			Ok(()) => Ok(()),
		}
	}
}

/// The `vscode:openFiles` event for these files.
pub(crate) fn open_files_event(paths: &[PathBuf]) -> Json {
	ipaths_event(paths.iter().map(|p| crate::window_config::path_to_open(p, None)).collect())
}

/// The same event for ready-made `IPath`s (with selections).
pub(crate) fn ipaths_event(files: Vec<Json>) -> Json {
	json!({ "channel": "vscode:openFiles", "args": [{ "filesToOpenOrCreate": files }] })
}

/// What `openWindow` asked for: `openWindow(options)` (an empty window) or `openWindow(toOpen[], options)`.
#[derive(Debug, PartialEq)]
struct OpenRequest {
	/// Folders and `.code-workspace` files, each for its own window.
	workspaces: Vec<PathBuf>,
	files: Vec<PathBuf>,
	/// Open in a new window instead of the calling one.
	new_window: bool,
}

/// What `open_in` did with a folder.
#[derive(Debug, PartialEq)]
pub(crate) enum Open {
	/// The folder is already open in this window: focus it.
	Focus(String),
	/// Load it into the calling window.
	Reuse,
	New,
}

fn decide(existing: Option<String>, reuse: bool) -> Open {
	match existing {
		Some(label) => Open::Focus(label),
		None if reuse => Open::Reuse,
		None => Open::New,
	}
}

/// Parses `[windowId, options]` or `[windowId, toOpen[], options]`. Non-`file:` URIs are skipped.
/// `None`: an empty `toOpen` list, which opens nothing.
fn open_request(args: &[Json]) -> Option<OpenRequest> {
	let (to_open, options) = match args.get(1) {
		Some(Json::Array(items)) if items.is_empty() => return None,
		Some(Json::Array(items)) => (items.as_slice(), args.get(2)),
		options => (&[][..], options),
	};
	let flag = |name: &str| options.and_then(|o| o[name].as_bool()).unwrap_or(false);
	let path = |item: &Json, key: &str| super::file_path(&item[key]).ok();
	let workspaces: Vec<PathBuf> = to_open.iter().filter_map(|i| path(i, "folderUri").or_else(|| path(i, "workspaceUri"))).collect();
	let files: Vec<PathBuf> = to_open.iter().filter_map(|i| path(i, "fileUri")).collect();
	// Upstream: an empty window is new unless `forceReuseWindow`; folders reuse the window unless `forceNewWindow` / `preferNewWindow`.
	// shortcut: window.openFoldersInNewWindow setting is ignored, read it if users ask
	let new_window = !flag("forceReuseWindow") && (to_open.is_empty() || flag("forceNewWindow") || flag("preferNewWindow"));
	// Upstream opens nothing when no entry is a URI it can open (e.g. only virtual-FS folders).
	if !to_open.is_empty() && workspaces.is_empty() && files.is_empty() {
		return None;
	}
	Some(OpenRequest { workspaces, files, new_window })
}

/// Upstream's macOS `mnemonicButtonLabel`: drops `&&` and `(&&X)`.
fn strip_mnemonics(label: &str) -> String {
	let mut out = String::new();
	let mut rest = label;
	while !rest.is_empty() {
		let bytes = rest.as_bytes();
		if bytes.starts_with(b"(&&") && bytes.len() >= 5 && bytes[4] == b')' && (bytes[3].is_ascii_alphanumeric() || bytes[3] == b'_') {
			rest = &rest[5..];
		} else if bytes.starts_with(b"&&") {
			rest = &rest[2..];
		} else {
			let c = rest.chars().next().unwrap();
			out.push(c);
			rest = &rest[c.len_utf8()..];
		}
	}
	out
}

/// The plugin's button set for the labels, the labels shown, and each shown button's original index.
/// shortcut: at most 3 buttons (tauri-plugin-dialog); extra middle buttons are dropped.
fn message_buttons(labels: &[String], cancel_id: Option<usize>) -> (MessageDialogButtons, Vec<String>, Vec<usize>) {
	let mut picked: Vec<usize> = (0..labels.len()).collect();
	if labels.len() > 3 {
		let cancel = cancel_id.filter(|c| (2..labels.len()).contains(c)).unwrap_or(labels.len() - 1);
		picked = vec![0, 1, cancel];
	}
	let mut shown: Vec<String> = picked.iter().map(|&i| strip_mnemonics(&labels[i])).collect();
	if shown.is_empty() {
		shown.push("OK".into());
		picked.push(0);
	}
	let buttons = match shown.as_slice() {
		[a] => MessageDialogButtons::OkCustom(a.clone()),
		[a, b] => MessageDialogButtons::OkCancelCustom(a.clone(), b.clone()),
		[a, b, c] => MessageDialogButtons::YesNoCancelCustom(a.clone(), b.clone(), c.clone()),
		_ => unreachable!(),
	};
	(buttons, shown, picked)
}

/// The original index of the clicked button; a dismissed dialog gives `cancelId`, else the last button.
fn answer_index(shown: &[String], picked: &[usize], result: &MessageDialogResult, cancel_id: Option<usize>) -> usize {
	match result {
		MessageDialogResult::Custom(label) => shown.iter().position(|s| s == label).map(|i| picked[i]),
		_ => None,
	}
	.unwrap_or_else(|| cancel_id.filter(|i| picked.contains(i)).unwrap_or(picked[picked.len() - 1]))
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
			tauri::async_runtime::spawn_blocking(move || host.handle(&command, &args))
				.await
				.map_err(|e| CallError::message(e.to_string()))?
				.map(|json| if json.is_null() { Value::Undefined } else { Value::from_json(json) })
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

fn positive_pid(pid: &Json) -> Option<libc::pid_t> {
	pid.as_i64().filter(|p| *p > 0).and_then(|p| libc::pid_t::try_from(p).ok())
}

/// Node's `process.kill(pid, name)`: the POSIX signal names it accepts on macOS that we support.
fn signal_number(name: &str) -> Option<i32> {
	Some(match name {
		"SIGTERM" => libc::SIGTERM,
		"SIGKILL" => libc::SIGKILL,
		"SIGINT" => libc::SIGINT,
		"SIGHUP" => libc::SIGHUP,
		"SIGQUIT" => libc::SIGQUIT,
		"SIGUSR1" => libc::SIGUSR1,
		"SIGUSR2" => libc::SIGUSR2,
		"SIGSTOP" => libc::SIGSTOP,
		"SIGCONT" => libc::SIGCONT,
		_ => return None,
	})
}

/// Electron's `webContents.paste()`: `[NSApp sendAction:@selector(paste:) to:nil from:nil]`, which the
/// key window's first responder (the focused WKWebView) handles like Edit > Paste. Main thread only.
// shortcut: macOS only, raw libobjc calls (kept instead of objc2, which tauri pulls in, to avoid an extra direct dependency).
fn trigger_paste() {
	use std::ffi::{c_char, c_void};
	type Id = *mut c_void;
	#[link(name = "objc")]
	unsafe extern "C" {
		fn objc_getClass(name: *const c_char) -> Id;
		fn sel_registerName(name: *const c_char) -> Id;
		fn objc_msgSend();
	}
	// SAFETY: objc_msgSend is cast to each message's exact signature; NSApplication exists in a Tauri app.
	unsafe {
		let send: unsafe extern "C" fn(Id, Id) -> Id = std::mem::transmute(objc_msgSend as unsafe extern "C" fn());
		let send_action: unsafe extern "C" fn(Id, Id, Id, Id, Id) -> i8 = std::mem::transmute(objc_msgSend as unsafe extern "C" fn());
		let app = send(objc_getClass(c"NSApplication".as_ptr()), sel_registerName(c"sharedApplication".as_ptr()));
		send_action(app, sel_registerName(c"sendAction:to:from:".as_ptr()), sel_registerName(c"paste:".as_ptr()), std::ptr::null_mut(), std::ptr::null_mut());
	}
}

// LANG: an app started from Finder has none, and pbcopy/pbpaste then use MacRoman instead of UTF-8.
fn pbpaste() -> String {
	std::process::Command::new("pbpaste").env("LANG", "en_US.UTF-8").output().map(|o| String::from_utf8_lossy(&o.stdout).into_owned()).unwrap_or_default()
}

fn pbcopy(text: &str) -> Result<(), CallError> {
	use std::io::Write;
	let fail = |e: std::io::Error| CallError::message(e.to_string());
	let mut child = std::process::Command::new("pbcopy").env("LANG", "en_US.UTF-8").stdin(std::process::Stdio::piped()).spawn().map_err(fail)?;
	child.stdin.take().unwrap().write_all(text.as_bytes()).map_err(fail)?;
	child.wait().map_err(fail)?;
	Ok(())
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
	#[test]
	fn signal_names_map_to_libc() {
		assert_eq!(super::signal_number("SIGINT"), Some(libc::SIGINT));
		assert_eq!(super::signal_number("SIGKILL"), Some(libc::SIGKILL));
		assert_eq!(super::signal_number("SIGNOPE"), None);
	}

	use super::*;

	#[test]
	fn open_request_parses_both_overloads() {
		let uri = |p: &str| json!({ "scheme": "file", "path": p });
		assert_eq!(open_request(&[json!(1), json!([]), json!({ "forceNewWindow": true })]), None, "empty list opens nothing");
		let empty = open_request(&[json!(1), json!({})]).unwrap();
		assert_eq!(empty, OpenRequest { workspaces: vec![], files: vec![], new_window: true });
		assert!(open_request(&[json!(1)]).unwrap().new_window, "no options: a new empty window");
		assert!(!open_request(&[json!(1), json!({ "forceReuseWindow": true })]).unwrap().new_window, "Close Folder empties this window");
		let to_open = json!([{ "folderUri": uri("/a") }, { "workspaceUri": uri("/w.code-workspace") }, { "fileUri": uri("/f.rs") }, { "folderUri": { "scheme": "vscode-remote", "path": "/r" } }]);
		let reuse = open_request(&[json!(1), to_open.clone(), json!({})]).unwrap();
		assert_eq!(reuse, OpenRequest { workspaces: vec!["/a".into(), "/w.code-workspace".into()], files: vec!["/f.rs".into()], new_window: false });
		assert!(open_request(&[json!(1), to_open.clone(), json!({ "forceNewWindow": true })]).unwrap().new_window);
		assert!(open_request(&[json!(1), to_open.clone(), json!({ "preferNewWindow": true })]).unwrap().new_window);
		assert!(!open_request(&[json!(1), to_open, json!({ "forceNewWindow": true, "forceReuseWindow": true })]).unwrap().new_window);
		assert_eq!(open_request(&[json!(1), json!([{ "folderUri": { "scheme": "vscode-remote", "path": "/r" } }]), json!({})]), None, "only unopenable URIs: nothing");
	}

	#[test]
	fn positive_pid_refuses_group_and_broadcast_pids() {
		assert_eq!(positive_pid(&json!(42)), Some(42));
		for bad in [json!(0), json!(-1), json!(null), json!("42"), json!(1u64 << 40)] {
			assert_eq!(positive_pid(&bad), None, "{bad}");
		}
	}

	#[test]
	fn open_in_focuses_an_open_folder_first() {
		assert_eq!(decide(Some("window-2".into()), true), Open::Focus("window-2".into()));
		assert_eq!(decide(Some("window-2".into()), false), Open::Focus("window-2".into()));
		assert_eq!(decide(None, true), Open::Reuse);
		assert_eq!(decide(None, false), Open::New);
	}

	#[test]
	fn safe_for_script_refuses_quotes_and_backslashes() {
		assert!(safe_for_script(Path::new("/usr/local/bin/tenacity")));
		for bad in ["/a'b", "/a\"b", "/a\\b"] {
			assert!(!safe_for_script(Path::new(bad)), "{bad}");
		}
	}

	#[test]
	fn find_free_port_skips_a_busy_port() {
		let busy = std::net::TcpListener::bind(("127.0.0.1", 0)).unwrap();
		let port = busy.local_addr().unwrap().port();
		assert_ne!(find_free_port(port, 10, 1), port);
		assert_eq!(find_free_port(port, 1, 1), 0, "gives up after the allowed tries");
	}

	#[test]
	fn message_box_answers_map_to_button_indexes() {
		let labels: Vec<String> = ["Save", "Don't Save", "Cancel"].map(String::from).to_vec();
		let (_, shown, picked) = message_buttons(&labels, None);
		let custom = |l: &str| MessageDialogResult::Custom(l.into());
		assert_eq!(answer_index(&shown, &picked, &custom("Don't Save"), None), 1);
		assert_eq!(answer_index(&shown, &picked, &MessageDialogResult::Cancel, Some(1)), 1, "dismiss uses cancelId");
		assert_eq!(answer_index(&shown, &picked, &MessageDialogResult::Cancel, None), 2, "else the last button");
		assert_eq!(message_buttons(&[], None).1, ["OK"]);
	}

	#[test]
	fn more_than_three_buttons_keep_the_cancel_button() {
		let labels: Vec<String> = ["A", "B", "C", "Cancel"].map(String::from).to_vec();
		let (_, shown, picked) = message_buttons(&labels, Some(3));
		assert_eq!(shown, ["A", "B", "Cancel"]);
		assert_eq!(answer_index(&shown, &picked, &MessageDialogResult::Custom("Cancel".into()), Some(3)), 3);
	}

	#[test]
	fn shell_command_target_prefers_the_bundle_script() {
		let root = std::env::temp_dir().join(format!("tenacity-shellcmd-{}", std::process::id()));
		let dev = root.join("resources/darwin/bin");
		std::fs::create_dir_all(&dev).unwrap();
		assert_eq!(shell_command_target(&root), None);
		std::fs::write(dev.join("tenacity"), "").unwrap();
		assert_eq!(shell_command_target(&root), Some(dev.join("tenacity")));
		std::fs::create_dir_all(root.join("bin")).unwrap();
		std::fs::write(root.join("bin/tenacity"), "").unwrap();
		assert_eq!(shell_command_target(&root), Some(root.join("bin/tenacity")));
		std::fs::remove_dir_all(&root).unwrap();
	}

	#[test]
	fn resize_events_carry_the_window_id() {
		assert!(resize_events(2, (false, false), (false, false)).is_empty());
		assert_eq!(resize_events(2, (false, false), (true, false)), vec![("onDidMaximizeWindow", json!(2))]);
		assert_eq!(resize_events(3, (true, false), (false, true)), vec![("onDidUnmaximizeWindow", json!(3)), ("onDidChangeWindowFullScreen", json!({ "windowId": 3, "fullscreen": true }))]);
	}

	#[test]
	fn mnemonics_are_stripped() {
		assert_eq!(strip_mnemonics("Do&&n't Save"), "Don't Save");
		assert_eq!(strip_mnemonics("保存(&&S)"), "保存");
		assert_eq!(strip_mnemonics("&&Yes"), "Yes");
	}
}
