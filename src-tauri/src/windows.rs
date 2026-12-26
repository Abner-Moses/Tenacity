//! The workbench windows: the registry (`Windows`), and opening and focusing them.

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};

use tauri::ipc::{Channel, InvokeResponseBody};
use tauri::{AppHandle, Manager, WebviewUrl, WebviewWindowBuilder};
use vscode_ipc::ChannelServer;

use crate::{launch, node_arch, protocol, services, webview_server, window_config};

const PRELOAD: &str = include_str!("../../preload/preload.js");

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

	/// Opens files in a window: an event once its workbench listens, else with its startup files.
	/// shortcut: files that arrive between the window's `vscode:windowConfig` and its `vscode:hello` are lost.
	pub fn open_files(&self, label: &str, files: Vec<serde_json::Value>) {
		{
			let mut r = self.0.lock().unwrap();
			let Some(w) = r.by_label.get_mut(label) else { return };
			if w.channel.is_none() {
				return w.files.extend(files);
			}
		}
		self.send_to(label, &services::native_host::open::ipaths_event(files));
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

	pub fn connect(&self, label: &str, channel: Channel<InvokeResponseBody>, server: Option<Arc<ChannelServer>>) {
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

/// What `window.vscode.process` reports before the window config arrives.
fn boot_info(app_root: &std::path::Path, tauri::window::Color(r, g, b, _): tauri::window::Color) -> serde_json::Value {
	serde_json::json!({
		"platform": "darwin", // shortcut: macOS only, map the other OS names when Windows starts
		"arch": node_arch(),
		// vars_os: `vars()` panics on a non-Unicode variable.
		"env": std::env::vars_os().map(|(k, v)| (k.to_string_lossy().into_owned(), v.to_string_lossy().into_owned())).collect::<std::collections::HashMap<_, _>>(),
		"execPath": std::env::current_exe().ok(),
		"appRoot": app_root,
		// No `electron` key, on purpose: platform.ts then treats us as native but not Electron.
		"versions": { "tenacity": env!("CARGO_PKG_VERSION") },
		// Tenacity-only: lets the preload forward renderer errors to stderr in debug builds (W28).
		"dev": window_config::DEV,
		// Tenacity-only: the page's color until the workbench draws.
		"background": format!("rgb({r}, {g}, {b})"),
	})
}

/// Opens a new workbench window on `folder` (a folder or `.code-workspace` file, or none for an
/// empty window) and returns its label. Safe from any thread: the window is built on the main thread.
pub fn open_window(app: &AppHandle, folder: Option<PathBuf>) -> tauri::Result<String> {
	open_window_with(app, folder, Vec::new())
}

/// Like `open_window`, and the window opens `files` (`IPath`s) at startup.
pub fn open_window_with(app: &AppHandle, folder: Option<PathBuf>, files: Vec<serde_json::Value>) -> tauri::Result<String> {
	let (label, id) = app.state::<Windows>().add(folder, files);
	let main = app.state::<window_config::Main>();
	let webview_port = main.webview.0;
	let pages = main.pages();
	let url = format!("vscode-file://vscode-app{}", main.workbench_html().display()).parse().map_err(tauri::Error::InvalidUrl)?;
	let background = main.background();
	let preload = PRELOAD.replace("__TENACITY_BOOT__", &boot_info(&main.app_root, background).to_string());
	let (handle, l) = (app.clone(), label.clone());
	// Runs inline when already on the main thread (setup), else queued on the event loop.
	let queued = app.run_on_main_thread(move || {
		let builder = WebviewWindowBuilder::new(&handle, &l, WebviewUrl::CustomProtocol(url))
			.title("Tenacity")
			.inner_size(1200.0, 800.0)
			.min_inner_size(400.0, 270.0)
			.background_color(background)
			.initialization_script(&preload)
			// Upstream app.ts `will-navigate` / `setWindowOpenHandler`: the window never leaves the workbench,
			// so no other page gets the preload (and with it the environment).
			// wry gives no frame info, so this also filters iframes: allow the loopback webview origin (W14)
			// and only our own two vscode-file pages (upstream `isAllowedVsCodeFileRequest`), since that origin reaches IPC.
			.on_navigation(move |url| {
				(url.scheme() == "vscode-file" && protocol::allowed_page(url.host_str(), url.path(), &pages)) || (url.scheme() == "http" && url.host_str().zip(url.port()).is_some_and(|(h, p)| webview_server::host_ok(&format!("{h}:{p}"), webview_port)))
			})
			.on_new_window(|_, _| tauri::webview::NewWindowResponse::Deny);
		#[cfg(target_os = "macos")]
		let builder = builder.title_bar_style(tauri::TitleBarStyle::Overlay).hidden_title(true);
		match builder.build() {
			Ok(_) => handle.state::<std::sync::Arc<services::native_host::NativeHost>>().fire("onDidOpenMainWindow", serde_json::json!(id)),
			Err(e) => {
				eprintln!("Tenacity: cannot open window: {e}");
				handle.state::<Windows>().remove(&l);
			}
		}
	});
	if let Err(e) = queued {
		app.state::<Windows>().remove(&label);
		return Err(e);
	}
	Ok(label)
}

/// Like upstream: a folder already open in a window focuses that window, else it opens in a new one.
pub fn open_folder(app: &AppHandle, folder: PathBuf) -> tauri::Result<()> {
	open_launch(app, launch::Launch { folder: Some(folder), files: Vec::new() })
}

/// A command line from this or a second launch: the folder as in `open_folder`, its files in that window; without a
/// folder, files open in the focused window.
pub fn open_launch(app: &AppHandle, launch: launch::Launch) -> tauri::Result<()> {
	let windows = app.state::<Windows>();
	let files = launch.ipaths();
	let Some(folder) = launch.folder else {
		return match (launch.files.is_empty(), windows.focused()) {
			(false, Some(label)) => {
				windows.open_files(&label, files);
				Ok(())
			}
			// No window (the app keeps running on macOS): open an empty one with the files.
			(false, None) => open_window_with(app, None, files).map(drop),
			(true, Some(label)) => focus(app, &label),
			(true, None) => Ok(()),
		};
	};
	match windows.with_folder(&folder) {
		Some(label) => {
			if !files.is_empty() {
				windows.open_files(&label, files);
			}
			focus(app, &label)
		}
		None => open_window_with(app, Some(folder), files).map(drop),
	}
}

pub fn focus(app: &AppHandle, label: &str) -> tauri::Result<()> {
	if let Some(window) = app.get_webview_window(label) {
		window.unminimize()?;
		window.set_focus()?;
	}
	Ok(())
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
	fn files_wait_for_a_window_that_has_not_connected() {
		let w = Windows::default();
		let (a, _) = w.add(None, Vec::new());
		w.open_files(&a, vec![serde_json::json!("early")]);
		assert_eq!(w.take_files(&a), ["early"]);
		let (ca, seen) = recorder();
		w.connect(&a, ca, None);
		w.open_files(&a, vec![serde_json::json!("late")]);
		assert!(w.take_files(&a).is_empty());
		assert_eq!(seen.lock().unwrap().len(), 1);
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
