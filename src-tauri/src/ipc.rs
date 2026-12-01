//! The renderer side of IPC: what Electron's `ipcMain` did for the workbench window.
//!
//! - `vscode_hello` (Electron: `vscode:hello`) creates this window's `ChannelServer`; replies and
//!   events go back as raw bytes over the Tauri `Channel` the preload passes in.
//! - `vscode_message` (Electron: `vscode:message`) carries one binary RPC message (raw body).
//! - `vscode_invoke` / `vscode_send` carry the handful of named `vscode:*` channels
//!   (inventory in docs/AUDIT.md). None are ported yet; they fail loudly.

use std::collections::HashMap;
use std::sync::{Arc, Mutex};

use tauri::ipc::{Channel, InvokeBody, InvokeResponseBody, Request};
use tauri::{State, WebviewWindow};
use vscode_ipc::ChannelServer;

#[derive(Default)]
pub struct Servers(Mutex<HashMap<String, Arc<ChannelServer>>>);

#[tauri::command]
pub fn vscode_hello(window: WebviewWindow, servers: State<'_, Servers>, on_message: Channel<InvokeResponseBody>) {
	let ctx = format!("window:{}", window.label());
	let runtime = match tauri::async_runtime::handle() {
		tauri::async_runtime::RuntimeHandle::Tokio(handle) => handle,
	};
	let server = ChannelServer::new(ctx, runtime, move |bytes| {
		let _ = on_message.send(InvokeResponseBody::Raw(bytes));
	});
	// Channels get registered here as they are ported, e.g.
	// server.register("storage", Arc::new(services::storage::Channel::new(..)));
	// A reload sends `vscode:hello` again; replacing the server drops the old subscriptions.
	servers.0.lock().unwrap().insert(window.label().to_owned(), server);
}

#[tauri::command]
pub fn vscode_message(window: WebviewWindow, servers: State<'_, Servers>, request: Request<'_>) -> Result<(), String> {
	let InvokeBody::Raw(bytes) = request.body() else {
		return Err("vscode_message expects a raw binary body".into());
	};
	let server = servers.0.lock().unwrap().get(window.label()).cloned().ok_or("vscode_hello was not called")?;
	server.handle(bytes).map_err(|e| e.to_string())
}

#[tauri::command]
pub fn vscode_invoke(channel: String, args: Vec<serde_json::Value>) -> Result<serde_json::Value, String> {
	let _ = args;
	Err(format!("Tenacity: IPC channel '{channel}' is not implemented yet"))
}

#[tauri::command]
pub fn vscode_send(channel: String, args: Vec<serde_json::Value>) {
	let _ = args;
	eprintln!("Tenacity: ignoring IPC message on unported channel '{channel}'");
}
