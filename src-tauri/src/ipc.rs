//! The renderer side of IPC: what Electron's `ipcMain` did for the workbench window.
//!
//! - `vscode_hello` (Electron: `vscode:hello`) creates this window's `ChannelServer`; replies and
//!   events go back as raw bytes over the Tauri `Channel` the preload passes in.
//! - `vscode_message` (Electron: `vscode:message`) carries one binary RPC message (raw body).
//! - `vscode_invoke` / `vscode_send` carry the handful of named `vscode:*` channels
//!   (inventory in docs/AUDIT.md). Unported ones fail loudly.

use std::collections::HashMap;
use std::path::PathBuf;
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
	/// The folder or `.code-workspace` file open in this window, if any.
	folder: Option<PathBuf>,
	/// `IPath`s the window opens at startup (`filesToOpenOrCreate`), taken by its first `vscode:windowConfig`.
	files: Vec<serde_json::Value>,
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
	fn target(&self) -> Option<(&String, &Window)> {
		self.focused.as_ref().and_then(|l| self.by_label.get_key_value(l)).or_else(|| self.by_label.iter().min_by_key(|(_, w)| w.id))
	}
}

/// The window registry, keyed by Tauri window label. Ids start at 1 and are never reused in a run.
/// Every method locks briefly and copies out: never call Tauri while holding the lock.
#[derive(Default)]
pub struct Windows(Mutex<Registry>);

impl Windows {
	/// Registers a new window showing `folder`; returns its Tauri label (`window-<id>`) and id.
	pub fn add(&self, folder: Option<PathBuf>, files: Vec<serde_json::Value>) -> (String, u32) {
		let mut r = self.0.lock().unwrap();
		r.last_id += 1;
		let id = r.last_id;
		let label = format!("window-{id}");
		r.by_label.insert(label.clone(), Window { id, folder, files, channel: None, server: None });
		(label, id)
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

	pub fn label(&self, id: u32) -> Option<String> {
		self.0.lock().unwrap().by_label.iter().find(|(_, w)| w.id == id).map(|(l, _)| l.clone())
	}

	/// Every window's label, oldest first.
	pub fn labels(&self) -> Vec<String> {
		let r = self.0.lock().unwrap();
		let mut windows: Vec<_> = r.by_label.iter().map(|(l, w)| (w.id, l.clone())).collect();
		windows.sort();
		windows.into_iter().map(|(_, l)| l).collect()
	}

	/// The open folders, the focused window's last (it reopens on top); `None` without any window.
	pub fn session(&self) -> Option<Vec<PathBuf>> {
		let r = self.0.lock().unwrap();
		let mut windows: Vec<_> = r.by_label.iter().map(|(l, w)| (r.focused.as_ref() == Some(l), w.id, w.folder.clone())).collect();
		windows.sort();
		(!windows.is_empty()).then(|| windows.into_iter().filter_map(|(_, _, folder)| folder).collect())
	}

	pub fn count(&self) -> usize {
		self.0.lock().unwrap().by_label.len()
	}

	pub fn folder(&self, label: &str) -> Option<PathBuf> {
		self.0.lock().unwrap().by_label.get(label).and_then(|w| w.folder.clone())
	}

	pub fn take_files(&self, label: &str) -> Vec<serde_json::Value> {
		self.0.lock().unwrap().by_label.get_mut(label).map(|w| std::mem::take(&mut w.files)).unwrap_or_default()
	}

	/// Opens files in the focused window: an event once its workbench listens, else with its startup files.
	/// shortcut: files that arrive between the window's `vscode:windowConfig` and its `vscode:hello` are lost.
	pub fn open_files(&self, files: Vec<serde_json::Value>) {
		if self.connected() {
			return self.send_focused(&crate::services::native_host::ipaths_event(files));
		}
		if let Some(label) = self.focused()
			&& let Some(w) = self.0.lock().unwrap().by_label.get_mut(&label)
		{
			w.files.extend(files);
		}
	}

	pub fn set_folder(&self, label: &str, folder: Option<PathBuf>) {
		if let Some(w) = self.0.lock().unwrap().by_label.get_mut(label) {
			w.folder = folder;
		}
	}

	/// The window that has `folder` open, if any.
	pub fn with_folder(&self, folder: &std::path::Path) -> Option<String> {
		// Ignores case like upstream's `extUriBiasedIgnorePathCase`: macOS volumes are case-insensitive by default.
		let key = |p: &std::path::Path| p.to_string_lossy().to_lowercase();
		let folder = key(folder);
		self.0.lock().unwrap().by_label.iter().find(|(_, w)| w.folder.as_deref().map(key).as_deref() == Some(folder.as_str())).map(|(l, _)| l.clone())
	}

	/// The focused (else last focused, else oldest) window's label.
	pub fn focused(&self) -> Option<String> {
		self.0.lock().unwrap().target().map(|(l, _)| l.clone())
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
		self.0.lock().unwrap().target().and_then(|(_, w)| w.server.clone())
	}

	/// Has the focused (else last focused, else oldest) workbench said hello yet? (Finder events can arrive before it.)
	pub fn connected(&self) -> bool {
		self.0.lock().unwrap().target().is_some_and(|(_, w)| w.channel.is_some())
	}

	/// Sends a named event to the focused (else last focused, else oldest) window.
	pub fn send_focused(&self, event: &serde_json::Value) {
		let channel = self.0.lock().unwrap().target().and_then(|(_, w)| w.channel.clone());
		send(channel, event);
	}

	/// Sends a named event to one window.
	pub fn send_to(&self, label: &str, event: &serde_json::Value) {
		let channel = self.0.lock().unwrap().by_label.get(label).and_then(|w| w.channel.clone());
		send(channel, event);
	}

	fn connect(&self, label: &str, channel: Channel<InvokeResponseBody>, server: Option<Arc<ChannelServer>>) {
		if let Some(w) = self.0.lock().unwrap().by_label.get_mut(label) {
			w.channel = Some(channel);
			w.server = server;
		}
	}
}

fn send(channel: Option<Channel<InvokeResponseBody>>, event: &serde_json::Value) {
	if let Some(channel) = channel {
		let _ = channel.send(InvokeResponseBody::Json(event.to_string()));
	}
}

// Tauri injects each `State` as its own argument, so the count is fixed by the services.
#[allow(clippy::too_many_arguments)]
#[tauri::command]
pub fn vscode_hello(window: WebviewWindow, windows: State<'_, Windows>, main: State<'_, Main>, native_host: State<'_, Arc<NativeHost>>, menubar: State<'_, Arc<Menubar>>, pty: State<'_, Arc<crate::services::pty_host::Channel>>, ports: State<'_, Arc<crate::services::message_port::Ports>>, on_message: Channel<InvokeResponseBody>) -> Result<(), String> {
	windows.id(window.label()).ok_or_else(|| format!("unknown window '{}'", window.label()))?;
	let ctx = format!("window:{}", window.label());
	let tauri::async_runtime::RuntimeHandle::Tokio(runtime) = tauri::async_runtime::handle();
	let channel = on_message.clone();
	// A new page is not ready until it calls `nativeHost.notifyReady`.
	window.state::<crate::services::lifecycle::Lifecycle>().reset(window.label());
	let server = ChannelServer::new(ctx, runtime, move |bytes| {
		let _ = on_message.send(InvokeResponseBody::Raw(bytes));
	});
	// Channels get registered here as they are ported.
	let shared_data_dir = main.shared_data_dir();
	server.register("logger", Arc::new(crate::services::logger::Channel::default()));
	server.register("webview", Arc::new(crate::services::webview::Channel));
	// `workspaces` keeps the recently-opened list in application shared storage, so it shares this channel.
	let storage = Arc::new(crate::services::storage::Channel::new(&main.user_data_dir, &shared_data_dir));
	server.register("storage", storage.clone());
	let workspaces = Arc::new(crate::services::workspaces::Channel::new(storage, &main.user_data_dir));
	// Like upstream main, add the opened folder to the recent list (a reload runs this again).
	let folder = windows.folder(window.label());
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
	server.register("userDataProfiles", Arc::new(crate::services::profiles::Channel::new(main.profile())));
	server.register("keyboardLayout", Arc::new(crate::services::keyboard_layout::Channel(window.app_handle().clone())));
	server.register("menubar", Arc::new(crate::services::menubar::Channel(menubar.inner().clone())));
	server.register("encryption", Arc::new(crate::services::encryption::Channel));
	server.register("localPty", pty.inner().clone());
	// One per window: a reload drops it with the old server, which kills that window's extension hosts.
	server.register("extensionHostStarter", Arc::new(crate::services::extension_host_starter::Channel::new(main.app_root.clone(), main.user_data_dir.clone(), window.label().to_owned(), ports.inner().clone())));
	server.register("update", Arc::new(window.state::<crate::services::update::Channel>().inner().clone()));
	server.register("url", Arc::new(crate::services::url::Channel(window.app_handle().clone())));
	server.register("externalTerminal", Arc::new(crate::services::external_terminal::Channel::new(main.app_root.clone())));
	server.register("extensionhostdebugservice", Arc::new(crate::services::extension_host_debug::Channel));
	// A reload sends `vscode:hello` again; replacing the server drops it (in-flight calls hold no
	// server reference), and dropping it aborts its calls and subscriptions.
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
			let folder = windows.folder(window.label());
			Ok(main.window_config(id, folder.as_deref(), windows.take_files(window.label()), window.theme().map_err(|e| e.to_string())? == tauri::Theme::Dark))
		}
		"vscode:fetchShellEnv" => Ok(serde_json::to_value(tauri::async_runtime::spawn_blocking(crate::shell_env::get).await.map_err(|e| e.to_string())?).unwrap()),
		_ => Err(format!("Tenacity: IPC channel '{channel}' is not implemented yet")),
	}
}

#[tauri::command]
pub fn vscode_send(app: tauri::AppHandle, window: WebviewWindow, channel: String, args: Vec<serde_json::Value>) {
	match channel.as_str() {
		// Answers to the quit / close veto (services/lifecycle.rs); only resolves a oneshot, never blocks.
		c if c.starts_with("vscode:ok") || c.starts_with("vscode:cancel") || c.starts_with("vscode:reply") => app.state::<crate::services::lifecycle::Lifecycle>().resolve(c),
		// Debug builds only: the preload forwards console errors here (W28).
		"vscode:rendererLog" => eprintln!("[renderer] {}", args.iter().map(|a| a.as_str().map_or_else(|| a.to_string(), str::to_owned)).collect::<Vec<_>>().join(" ")),
		c => match crate::services::shared_process::response_channel(c) {
			Some(response) => crate::services::shared_process::request(&app, window.label(), response, &args),
			None => eprintln!("Tenacity: ignoring IPC message on unported channel '{c}' {args:?}"),
		},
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
	fn session_lists_folders_focused_last() {
		let w = Windows::default();
		assert_eq!(w.session(), None);
		w.add(Some("/a".into()), Vec::new());
		w.add(None, Vec::new());
		w.add(Some("/b".into()), Vec::new());
		w.set_focused("window-1");
		assert_eq!(w.session(), Some(vec!["/b".into(), "/a".into()]));
	}

	#[test]
	fn windows_add_numbers_from_one() {
		let w = Windows::default();
		assert_eq!(w.add(None, Vec::new()), ("window-1".to_owned(), 1));
		assert_eq!(w.add(None, Vec::new()), ("window-2".to_owned(), 2));
		assert_eq!(w.id("window-1"), Some(1));
		assert_eq!(w.label(2).as_deref(), Some("window-2"));
		assert_eq!(w.id("nope"), None);
		assert_eq!(w.label(9), None);
	}

	#[test]
	fn ids_are_never_reused() {
		let w = Windows::default();
		w.add(None, Vec::new());
		let (b, _) = w.add(None, Vec::new());
		w.remove(&b);
		assert_eq!(w.add(None, Vec::new()).1, 3);
	}

	#[test]
	fn labels_are_unique() {
		let w = Windows::default();
		let (a, _) = w.add(None, Vec::new());
		let (b, _) = w.add(None, Vec::new());
		w.remove(&b);
		let (c, _) = w.add(None, Vec::new());
		assert_ne!(a, c);
		assert_ne!(b, c);
		assert_eq!(w.labels(), [a, c]);
		assert_eq!(w.count(), 2);
	}

	#[test]
	fn windows_own_their_folders() {
		let w = Windows::default();
		let (a, _) = w.add(Some("/a".into()), Vec::new());
		let (b, _) = w.add(None, Vec::new());
		assert_eq!(w.folder(&a), Some("/a".into()));
		assert_eq!(w.folder(&b), None);
		w.set_folder(&b, Some("/b".into()));
		assert_eq!(w.folder(&a), Some("/a".into()));
		assert_eq!(w.with_folder(std::path::Path::new("/b")), Some(b));
		assert_eq!(w.with_folder(std::path::Path::new("/c")), None);
		assert_eq!(w.with_folder(std::path::Path::new("/A")), Some(a));
	}

	#[test]
	fn remove_drops_entry() {
		let w = Windows::default();
		let (a, _) = w.add(None, Vec::new());
		w.set_focused(&a);
		w.remove(&a);
		assert_eq!(w.id(&a), None);
		assert_eq!(w.focused(), None);
		assert!(!w.connected());
	}

	#[test]
	fn send_focused_picks_focused_window() {
		let w = Windows::default();
		let (a, _) = w.add(None, Vec::new());
		let (b, _) = w.add(None, Vec::new());
		let (ca, seen_a) = recorder();
		let (cb, seen_b) = recorder();
		w.connect(&a, ca, None);
		w.connect(&b, cb, None);
		assert!(w.connected());
		// Nothing focused yet: the oldest window.
		assert_eq!(w.focused(), Some(a.clone()));
		w.send_focused(&serde_json::json!(1));
		w.set_focused(&b);
		w.send_focused(&serde_json::json!(2));
		w.send_to(&a, &serde_json::json!(3));
		assert_eq!(*seen_a.lock().unwrap(), ["1", "3"]);
		assert_eq!(*seen_b.lock().unwrap(), ["2"]);
	}
}
