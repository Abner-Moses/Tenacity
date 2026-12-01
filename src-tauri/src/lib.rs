//! Tenacity OSS main process. Replaces VS Code's Electron main process
//! (`src/vs/code/electron-main`) with Rust: it opens workbench windows, serves the app's files,
//! and answers the workbench's IPC.

mod ipc;
mod protocol;

use std::path::PathBuf;

use tauri::{WebviewUrl, WebviewWindowBuilder};

const PRELOAD: &str = include_str!("../../preload/preload.js");
const WORKBENCH: &str = "out/vs/code/electron-browser/workbench/workbench.html";

/// Where `out/`, `extensions/` and `node_modules/` live.
/// shortcut: dev builds use the repo checkout; switch to the bundle's resource dir when packaging lands.
fn app_root() -> PathBuf {
	std::env::var_os("TENACITY_APP_ROOT")
		.map(PathBuf::from)
		.unwrap_or_else(|| PathBuf::from(env!("CARGO_MANIFEST_DIR")).join(".."))
		.canonicalize()
		.expect("app root exists")
}

/// What `window.vscode.process` reports before the window config arrives.
fn boot_info(app_root: &std::path::Path) -> serde_json::Value {
	serde_json::json!({
		"platform": match std::env::consts::OS { "macos" => "darwin", "windows" => "win32", os => os },
		"arch": match std::env::consts::ARCH { "aarch64" => "arm64", "x86_64" => "x64", arch => arch },
		"env": std::env::vars().collect::<std::collections::HashMap<_, _>>(),
		"execPath": std::env::current_exe().ok(),
		"appRoot": app_root,
		// No `electron` key, on purpose: platform.ts then treats us as native but not Electron.
		"versions": { "tenacity": env!("CARGO_PKG_VERSION") },
	})
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
	let root = app_root();
	let roots = vec![root.clone()];
	let preload = PRELOAD.replace("__TENACITY_BOOT__", &boot_info(&root).to_string());

	tauri::Builder::default()
		.manage(ipc::Servers::default())
		.register_uri_scheme_protocol("vscode-file", move |_ctx, request| protocol::handle(request, &roots))
		.invoke_handler(tauri::generate_handler![ipc::vscode_hello, ipc::vscode_message, ipc::vscode_invoke, ipc::vscode_send])
		.setup(move |app| {
			let url = format!("vscode-file://vscode-app{}", root.join(WORKBENCH).display());
			let builder = WebviewWindowBuilder::new(app, "main", WebviewUrl::CustomProtocol(url.parse()?))
				.title("Tenacity OSS")
				.inner_size(1200.0, 800.0)
				.min_inner_size(400.0, 270.0)
				.initialization_script(&preload);
			#[cfg(target_os = "macos")]
			let builder = builder.title_bar_style(tauri::TitleBarStyle::Overlay).hidden_title(true);
			builder.build()?;
			Ok(())
		})
		.run(tauri::generate_context!())
		.expect("error while running Tenacity OSS");
}
