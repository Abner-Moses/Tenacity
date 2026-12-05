//! Tenacity OSS main process. Replaces VS Code's Electron main process
//! (`src/vs/code/electron-main`) with Rust: it opens workbench windows, serves the app's files,
//! and answers the workbench's IPC.

mod ipc;
mod launch;
mod protocol;
mod services;
mod shell_env;
mod window_config;

use std::path::PathBuf;

use tauri::{Manager, WebviewUrl, WebviewWindowBuilder};

const PRELOAD: &str = include_str!("../../preload/preload.js");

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
		"arch": node_arch(),
		"env": std::env::vars().collect::<std::collections::HashMap<_, _>>(),
		"execPath": std::env::current_exe().ok(),
		"appRoot": app_root,
		// No `electron` key, on purpose: platform.ts then treats us as native but not Electron.
		"versions": { "tenacity": env!("CARGO_PKG_VERSION") },
		// Tenacity-only: lets the preload forward renderer errors to stderr in debug builds (W28).
		"dev": window_config::DEV,
	})
}

/// Node's name for the CPU architecture (`process.arch`).
fn node_arch() -> &'static str {
	match std::env::consts::ARCH {
		"aarch64" => "arm64",
		"x86_64" => "x64",
		arch => arch,
	}
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
	if window_config::DEV {
		// SAFETY: no other threads exist yet. Like upstream's scripts/code.sh, so the workbench and
		// the Node processes it starts know they run out of sources.
		unsafe { std::env::set_var("VSCODE_DEV", "1") };
	}
	let root = app_root();
	let main = window_config::Main::new(root.clone()).expect("user data folder is writable");
	// shortcut: macOS only (Unix socket). A second launch hands its folder to the running app.
	let socket = main.user_data_dir.join("tenacity.sock");
	// If the socket can't be bound (e.g. path over the 104-byte sun_path limit), run without single-instance.
	let listener = match launch::claim(&socket) {
		Ok(launch::Claim::First(listener)) => Some(listener),
		Ok(launch::Claim::Running(stream)) => {
			let folder = main.folder.lock().unwrap().clone();
			if let Err(e) = launch::send(stream, folder.as_deref()) {
				eprintln!("tenacity: cannot hand the folder to the running app: {e}");
				std::process::exit(1);
			}
			std::process::exit(0);
		}
		Err(e) => {
			eprintln!("tenacity: single-instance disabled, cannot use {}: {e}", socket.display());
			None
		}
	};
	let url = format!("vscode-file://vscode-app{}", main.workbench_html().display());
	let roots = vec![root.clone()];
	let preload = PRELOAD.replace("__TENACITY_BOOT__", &boot_info(&root).to_string());

	tauri::Builder::default()
		.plugin(tauri_plugin_dialog::init())
		.manage(ipc::Windows::default())
		.manage(main)
		.register_uri_scheme_protocol("vscode-file", move |_ctx, request| protocol::handle(request, &roots))
		.invoke_handler(tauri::generate_handler![ipc::vscode_hello, ipc::vscode_message, ipc::vscode_invoke, ipc::vscode_send])
		.manage(services::lifecycle::Lifecycle::default())
		.manage(services::url::Urls::default())
		.on_window_event(|window, event| {
			match event {
				tauri::WindowEvent::CloseRequested { api, .. } => services::lifecycle::on_close_requested(window.app_handle(), api),
				tauri::WindowEvent::Focused(true) => window.state::<ipc::Windows>().set_focused(window.label()),
				tauri::WindowEvent::Destroyed => window.state::<ipc::Windows>().remove(window.label()),
				_ => {}
			}
			window.state::<std::sync::Arc<services::native_host::NativeHost>>().on_window_event(window, event)
		})
		.setup(move |app| {
			app.manage(services::native_host::NativeHost::new(app.handle().clone()));
			app.manage(services::menubar::Menubar::new(app.handle().clone()));
			app.on_menu_event(|app, event| app.state::<std::sync::Arc<services::menubar::Menubar>>().on_click(event.id().as_ref()));
			app.state::<ipc::Windows>().add("main");
			let builder = WebviewWindowBuilder::new(app, "main",WebviewUrl::CustomProtocol(url.parse()?))
				.title("Tenacity OSS")
				.inner_size(1200.0, 800.0)
				.min_inner_size(400.0, 270.0)
				.initialization_script(&preload);
			#[cfg(target_os = "macos")]
			let builder = builder.title_bar_style(tauri::TitleBarStyle::Overlay).hidden_title(true);
			builder.build()?;
			let handle = app.handle().clone();
			if let Some(listener) = listener {
			launch::serve(listener, move |folder| {
				let handle = handle.clone();
				// open_workspace may show a dialog: keep it off the socket thread and the main thread.
				std::thread::spawn(move || {
					// The same folder again only focuses the window; reopening it would reload it.
					let current = handle.state::<window_config::Main>().folder.lock().unwrap().clone();
					if let Some(folder) = folder.filter(|f| current.as_ref() != Some(f)) {
						let _ = handle.state::<std::sync::Arc<services::native_host::NativeHost>>().open_workspace(folder);
					}
					if let Some(window) = handle.get_webview_window("main") {
						let _ = window.unminimize();
						let _ = window.set_focus();
					}
				});
			});
			}
			Ok(())
		})
		.build(tauri::generate_context!())
		.expect("error while building Tenacity OSS")
		.run(|app, event| {
			#[cfg(target_os = "macos")] // shortcut: macOS only, Finder/Dock open events
			if let tauri::RunEvent::Opened { urls } = &event {
				services::open_files::open_urls(app, urls);
			}
			if let tauri::RunEvent::ExitRequested { api, .. } = event {
				services::lifecycle::on_exit_requested(app, &api);
			}
		});
}
