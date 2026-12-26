//! The renderer side of IPC: what Electron's `ipcMain` did for the workbench window.
//!
//! - `vscode_hello` (Electron: `vscode:hello`) creates this window's `ChannelServer`; replies and
//!   events go back as raw bytes over the Tauri `Channel` the preload passes in.
//! - `vscode_message` (Electron: `vscode:message`) carries one binary RPC message (raw body).
//! - `vscode_invoke` / `vscode_send` carry the handful of named `vscode:*` channels
//!   (inventory in docs/AUDIT.md). Unported ones fail loudly.

use std::sync::Arc;

use tauri::ipc::{Channel, InvokeBody, InvokeResponseBody, Request};
use tauri::{Manager, State, WebviewWindow};
use vscode_ipc::ChannelServer;

use crate::services::menubar::Menubar;
use crate::services::native_host::NativeHost;
use crate::window_config::Main;
// Other services still use `crate::ipc::Windows`.
pub use crate::windows::Windows;

#[tauri::command]
pub fn vscode_hello(window: WebviewWindow, on_message: Channel<InvokeResponseBody>) -> Result<(), String> {
	let (windows, main) = (window.state::<Windows>(), window.state::<Main>());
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
	if let Some(path) = windows.folder(window.label()).filter(|p| p.exists()) {
		let workspaces = workspaces.clone();
		// SQLite I/O: keep it off the main thread this command runs on.
		std::thread::spawn(move || {
			if let Err(e) = workspaces.add_recent(crate::window_config::recent(&path)) {
				eprintln!("Tenacity: cannot add to recently opened: {e:?}");
			}
		});
	}
	server.register("workspaces", workspaces);
	server.register("nativeHost", Arc::new(crate::services::native_host::Channel(window.state::<Arc<NativeHost>>().inner().clone())));
	server.register("localFilesystem", Arc::new(crate::services::files::Channel::default()));
	server.register("userDataProfiles", Arc::new(crate::services::profiles::Channel::new(main.profile())));
	server.register("keyboardLayout", Arc::new(crate::services::keyboard_layout::Channel(window.app_handle().clone())));
	server.register("menubar", Arc::new(crate::services::menubar::Channel(window.state::<Arc<Menubar>>().inner().clone())));
	server.register("encryption", Arc::new(crate::services::encryption::Channel));
	server.register("localPty", window.state::<Arc<crate::services::pty_host::Channel>>().inner().clone());
	// One per window: a reload drops it with the old server, which kills that window's extension hosts.
	server.register("extensionHostStarter", Arc::new(crate::services::extension_host_starter::Channel::new(main.app_root.clone(), main.user_data_dir.clone(), window.label().to_owned(), window.state::<Arc<crate::services::message_port::Ports>>().inner().clone())));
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
