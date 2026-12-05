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

/// The window's event channel (set by each `vscode:hello`): how main sends named events to it.
#[derive(Default)]
pub struct Renderer(Mutex<Option<Channel<InvokeResponseBody>>>);

impl Renderer {
	/// Has the workbench said hello yet? (Finder events can arrive before it.)
	pub fn connected(&self) -> bool {
		self.0.lock().unwrap().is_some()
	}

	/// shortcut: one window, so every event goes to it (upstream picks the window by id).
	pub fn send(&self, event: &serde_json::Value) {
		if let Some(window) = self.0.lock().unwrap().as_ref() {
			let _ = window.send(InvokeResponseBody::Json(event.to_string()));
		}
	}
}

#[derive(Default)]
pub struct Servers(Mutex<HashMap<String, Arc<ChannelServer>>>);

impl Servers {
	/// The window's server (main calling channels the renderer serves).
	pub fn get(&self, label: &str) -> Option<Arc<ChannelServer>> {
		self.0.lock().unwrap().get(label).cloned()
	}
}

#[tauri::command]
pub fn vscode_hello(window: WebviewWindow, servers: State<'_, Servers>, main: State<'_, Main>, native_host: State<'_, Arc<NativeHost>>, menubar: State<'_, Arc<Menubar>>, renderer: State<'_, Renderer>, on_message: Channel<InvokeResponseBody>) {
	let ctx = format!("window:{}", window.label());
	let runtime = match tauri::async_runtime::handle() {
		tauri::async_runtime::RuntimeHandle::Tokio(handle) => handle,
	};
	*renderer.0.lock().unwrap() = Some(on_message.clone());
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
	let folder = main.folder.lock().unwrap().clone().filter(|p| p.exists());
	if let Some(path) = folder {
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
	server.register("userDataProfiles", Arc::new(crate::services::profiles::Channel::new(main.window_config(1, false)["profiles"]["profile"].clone())));
	server.register("keyboardLayout", Arc::new(crate::services::keyboard_layout::Channel(window.app_handle().clone())));
	server.register("menubar", Arc::new(crate::services::menubar::Channel(menubar.inner().clone())));
	server.register("url", Arc::new(crate::services::url::Channel(window.app_handle().clone())));
	// A reload sends `vscode:hello` again; replacing the server drops the old subscriptions.
	servers.0.lock().unwrap().insert(window.label().to_owned(), server);
	// URLs that arrived before the workbench connected (cold start from `open tenacity://...`).
	crate::services::url::flush(window.app_handle());
}

#[tauri::command]
pub fn vscode_message(window: WebviewWindow, servers: State<'_, Servers>, request: Request<'_>) -> Result<(), String> {
	let InvokeBody::Raw(bytes) = request.body() else {
		return Err("vscode_message expects a raw binary body".into());
	};
	let server = servers.0.lock().unwrap().get(window.label()).cloned().ok_or("vscode_hello was not called")?;
	server.handle(bytes).map_err(|e| e.to_string())
}

// async: Tauri runs sync commands on the main thread, and fetchShellEnv can take seconds.
#[tauri::command]
pub async fn vscode_invoke(window: WebviewWindow, main: State<'_, Main>, channel: String) -> Result<serde_json::Value, String> {
	match channel.as_str() {
		// shortcut: one window, id 1; numbered windows come with multi-window support (step 6).
		"vscode:windowConfig" => Ok(main.window_config(1, window.theme().map_err(|e| e.to_string())? == tauri::Theme::Dark)),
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
