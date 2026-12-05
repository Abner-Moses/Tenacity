//! The renderer side of IPC: what Electron's `ipcMain` did for the workbench window.
//!
//! - `vscode_hello` (Electron: `vscode:hello`) creates this window's `ChannelServer`; replies and
//!   events go back as raw bytes over the Tauri `Channel` the preload passes in.
//! - `vscode_message` (Electron: `vscode:message`) carries one binary RPC message (raw body).
//! - `vscode_invoke` / `vscode_send` carry the handful of named `vscode:*` channels
//!   (inventory in docs/AUDIT.md). Unported ones fail loudly.

use std::collections::HashMap;
use std::sync::{Arc, Mutex};

use tauri::ipc::{Channel, InvokeBody, InvokeResponseBody, Request};
use tauri::{Manager, State, WebviewWindow};
use vscode_ipc::ChannelServer;

use crate::services::menubar::Menubar;
use crate::services::native_host::NativeHost;
use crate::window_config::Main;

/// One workbench window: its numeric id (upstream `windowId`), event channel and RPC server.
struct Window {
	id: u32,
	/// How main sends named events to the window (set by each `vscode:hello`).
	channel: Option<Channel<InvokeResponseBody>>,
	server: Option<Arc<ChannelServer>>,
}

#[derive(Default)]
struct Registry {
	last_id: u32,
	by_label: HashMap<String, Window>,
	focused: Option<String>,
}

impl Registry {
	/// The focused window, else the last focused one, else the oldest.
	fn target(&self) -> Option<&Window> {
		self.focused.as_ref().and_then(|l| self.by_label.get(l)).or_else(|| self.by_label.values().min_by_key(|w| w.id))
	}
}

/// The window registry, keyed by Tauri window label. Ids start at 1 and are never reused in a run.
/// Every method locks briefly and copies out: never call Tauri while holding the lock.
#[derive(Default)]
pub struct Windows(Mutex<Registry>);

impl Windows {
	/// Registers a new window and returns its id.
	pub fn add(&self, label: &str) -> u32 {
		let mut r = self.0.lock().unwrap();
		r.last_id += 1;
		let id = r.last_id;
		r.by_label.insert(label.to_owned(), Window { id, channel: None, server: None });
		id
	}

	pub fn remove(&self, label: &str) {
		let mut r = self.0.lock().unwrap();
		r.by_label.remove(label);
		if r.focused.as_deref() == Some(label) {
			r.focused = None;
		}
	}

	pub fn id(&self, label: &str) -> Option<u32> {
		self.0.lock().unwrap().by_label.get(label).map(|w| w.id)
	}

	pub fn set_focused(&self, label: &str) {
		self.0.lock().unwrap().focused = Some(label.to_owned());
	}

	/// The window's server (the renderer's RPC, and main calling channels the renderer serves).
	pub fn server(&self, label: &str) -> Option<Arc<ChannelServer>> {
		self.0.lock().unwrap().by_label.get(label).and_then(|w| w.server.clone())
	}

	/// The server of the focused (else last focused, else oldest) window.
	pub fn focused_server(&self) -> Option<Arc<ChannelServer>> {
		self.0.lock().unwrap().target().and_then(|w| w.server.clone())
	}

	/// Has the focused (else last focused, else oldest) workbench said hello yet? (Finder events can arrive before it.)
	pub fn connected(&self) -> bool {
		self.0.lock().unwrap().target().is_some_and(|w| w.channel.is_some())
	}

	/// Sends a named event to the focused (else last focused, else oldest) window.
	pub fn send_focused(&self, event: &serde_json::Value) {
		let channel = self.0.lock().unwrap().target().and_then(|w| w.channel.clone());
		if let Some(channel) = channel {
			let _ = channel.send(InvokeResponseBody::Json(event.to_string()));
		}
	}

	fn connect(&self, label: &str, channel: Channel<InvokeResponseBody>, server: Option<Arc<ChannelServer>>) {
		if let Some(w) = self.0.lock().unwrap().by_label.get_mut(label) {
			w.channel = Some(channel);
			w.server = server;
		}
	}
}

#[tauri::command]
pub fn vscode_hello(window: WebviewWindow, windows: State<'_, Windows>, main: State<'_, Main>, native_host: State<'_, Arc<NativeHost>>, menubar: State<'_, Arc<Menubar>>, on_message: Channel<InvokeResponseBody>) -> Result<(), String> {
	let id = windows.id(window.label()).ok_or_else(|| format!("unknown window '{}'", window.label()))?;
	let ctx = format!("window:{}", window.label());
	let runtime = match tauri::async_runtime::handle() {
		tauri::async_runtime::RuntimeHandle::Tokio(handle) => handle,
	};
	let channel = on_message.clone();
	// A new page is not ready until it calls `nativeHost.notifyReady`.
	window.state::<crate::services::lifecycle::Lifecycle>().set_ready(false);
	window.state::<crate::services::lifecycle::Lifecycle>().reset();
	let server = ChannelServer::new(ctx, runtime, move |bytes| {
		let _ = on_message.send(InvokeResponseBody::Raw(bytes));
	});
	// Channels get registered here as they are ported.
	let shared_data_dir = dirs::home_dir().unwrap_or_default().join(main.product["sharedDataFolderName"].as_str().unwrap_or(".tenacity-oss-shared"));
	server.register("logger", Arc::new(crate::services::logger::Channel::default()));
	// `workspaces` keeps the recently-opened list in application shared storage, so it shares this channel.
	let storage = Arc::new(crate::services::storage::Channel::new(&main.user_data_dir, &shared_data_dir));
	server.register("storage", storage.clone());
	let workspaces = Arc::new(crate::services::workspaces::Channel::new(storage, &main.user_data_dir));
	// Like upstream main, add the opened folder to the recent list (a reload runs this again).
	let folder = main.folder.lock().unwrap().clone();
	if let Some(path) = folder.clone().filter(|p| p.exists()) {
		let workspaces = workspaces.clone();
		// SQLite I/O: keep it off the main thread this command runs on.
		std::thread::spawn(move || {
			if let Err(e) = workspaces.add_recent(crate::window_config::recent(&path)) {
				eprintln!("Tenacity: cannot add to recently opened: {e:?}");
			}
		});
	}
	server.register("workspaces", workspaces);
	server.register("nativeHost", Arc::new(crate::services::native_host::Channel(native_host.inner().clone())));
	server.register("localFilesystem", Arc::new(crate::services::files::Channel::default()));
	server.register("userDataProfiles", Arc::new(crate::services::profiles::Channel::new(main.window_config(id, folder.as_deref(), false)["profiles"]["profile"].clone())));
	server.register("keyboardLayout", Arc::new(crate::services::keyboard_layout::Channel(window.app_handle().clone())));
	server.register("menubar", Arc::new(crate::services::menubar::Channel(menubar.inner().clone())));
	server.register("url", Arc::new(crate::services::url::Channel(window.app_handle().clone())));
	// A reload sends `vscode:hello` again; replacing the server drops the old subscriptions.
	windows.connect(window.label(), channel, Some(server));
	// URLs that arrived before the workbench connected (cold start from `open tenacity://...`).
	crate::services::url::flush(window.app_handle());
	Ok(())
}

#[tauri::command]
pub fn vscode_message(window: WebviewWindow, windows: State<'_, Windows>, request: Request<'_>) -> Result<(), String> {
	let InvokeBody::Raw(bytes) = request.body() else {
		return Err("vscode_message expects a raw binary body".into());
	};
	let server = windows.server(window.label()).ok_or("vscode_hello was not called")?;
	server.handle(bytes).map_err(|e| e.to_string())
}

// async: Tauri runs sync commands on the main thread, and fetchShellEnv can take seconds.
#[tauri::command]
pub async fn vscode_invoke(window: WebviewWindow, main: State<'_, Main>, windows: State<'_, Windows>, channel: String) -> Result<serde_json::Value, String> {
	match channel.as_str() {
		"vscode:windowConfig" => {
			let id = windows.id(window.label()).ok_or_else(|| format!("unknown window '{}'", window.label()))?;
			let folder = main.folder.lock().unwrap().clone();
			Ok(main.window_config(id, folder.as_deref(), window.theme().map_err(|e| e.to_string())? == tauri::Theme::Dark))
		}
		"vscode:fetchShellEnv" => Ok(serde_json::to_value(crate::shell_env::get()).unwrap()),
		_ => Err(format!("Tenacity: IPC channel '{channel}' is not implemented yet")),
	}
}

#[tauri::command]
pub fn vscode_send(app: tauri::AppHandle, channel: String, args: Vec<serde_json::Value>) {
	match channel.as_str() {
		// Answers to the quit / close veto (services/lifecycle.rs); only resolves a oneshot, never blocks.
		c if c.starts_with("vscode:ok") || c.starts_with("vscode:cancel") || c.starts_with("vscode:reply") => app.state::<crate::services::lifecycle::Lifecycle>().resolve(c),
		// Debug builds only: the preload forwards console errors here (W28).
		"vscode:rendererLog" => eprintln!("[renderer] {}", args.iter().map(|a| a.as_str().map_or_else(|| a.to_string(), str::to_owned)).collect::<Vec<_>>().join(" ")),
		_ => eprintln!("Tenacity: ignoring IPC message on unported channel '{channel}' {args:?}"),
	}
}

#[cfg(test)]
mod tests {
	use super::*;

	/// A channel that records the JSON events sent to it.
	fn recorder() -> (Channel<InvokeResponseBody>, Arc<Mutex<Vec<String>>>) {
		let seen = Arc::new(Mutex::new(Vec::new()));
		let s = seen.clone();
		let channel = Channel::new(move |body| {
			if let InvokeResponseBody::Json(json) = body {
				s.lock().unwrap().push(json);
			}
			Ok(())
		});
		(channel, seen)
	}

	#[test]
	fn windows_add_numbers_from_one() {
		let w = Windows::default();
		assert_eq!(w.add("main"), 1);
		assert_eq!(w.add("window-2"), 2);
		assert_eq!(w.id("main"), Some(1));
		assert_eq!(w.id("window-2"), Some(2));
		assert_eq!(w.id("nope"), None);
	}

	#[test]
	fn ids_are_never_reused() {
		let w = Windows::default();
		w.add("a");
		w.add("b");
		w.remove("b");
		assert_eq!(w.add("c"), 3);
	}

	#[test]
	fn remove_drops_entry() {
		let w = Windows::default();
		w.add("a");
		w.set_focused("a");
		w.remove("a");
		assert_eq!(w.id("a"), None);
		assert!(!w.connected());
	}

	#[test]
	fn send_focused_picks_focused_window() {
		let w = Windows::default();
		w.add("a");
		w.add("b");
		let (ca, seen_a) = recorder();
		let (cb, seen_b) = recorder();
		w.connect("a", ca, None);
		w.connect("b", cb, None);
		assert!(w.connected());
		// Nothing focused yet: the oldest window.
		w.send_focused(&serde_json::json!(1));
		w.set_focused("b");
		w.send_focused(&serde_json::json!(2));
		assert_eq!(*seen_a.lock().unwrap(), ["1"]);
		assert_eq!(*seen_b.lock().unwrap(), ["2"]);
	}
}
