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

use tauri::{AppHandle, Manager, WebviewUrl, WebviewWindowBuilder};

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
		"env": std::env::vars_os().map(|(k, v)| (k.to_string_lossy().into_owned(), v.to_string_lossy().into_owned())).collect::<std::collections::HashMap<_, _>>(),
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

/// Opens a new workbench window on `folder` (a folder or `.code-workspace` file, or none for an
/// empty window) and returns its label. Safe from any thread: the window is built on the main thread.
pub fn open_window(app: &AppHandle, folder: Option<PathBuf>) -> tauri::Result<String> {
	let (label, id) = app.state::<ipc::Windows>().add(folder);
	let main = app.state::<window_config::Main>();
	let url = format!("vscode-file://vscode-app{}", main.workbench_html().display()).parse().map_err(tauri::Error::InvalidUrl)?;
	let preload = PRELOAD.replace("__TENACITY_BOOT__", &boot_info(&main.app_root).to_string());
	let (handle, l) = (app.clone(), label.clone());
	// Runs inline when already on the main thread (setup), else queued on the event loop.
	app.run_on_main_thread(move || {
		let builder = WebviewWindowBuilder::new(&handle, &l, WebviewUrl::CustomProtocol(url))
			.title("Tenacity OSS")
			.inner_size(1200.0, 800.0)
			.min_inner_size(400.0, 270.0)
			.initialization_script(&preload);
		#[cfg(target_os = "macos")]
		let builder = builder.title_bar_style(tauri::TitleBarStyle::Overlay).hidden_title(true);
		match builder.build() {
			Ok(_) => handle.state::<std::sync::Arc<services::native_host::NativeHost>>().fire("onDidOpenMainWindow", serde_json::json!(id)),
			Err(e) => {
				eprintln!("Tenacity: cannot open window: {e}");
				handle.state::<ipc::Windows>().remove(&l);
			}
		}
	})?;
	Ok(label)
}

/// Like upstream: a folder already open in a window focuses that window, else it opens in a new one.
pub fn open_folder(app: &AppHandle, folder: PathBuf) -> tauri::Result<()> {
	match app.state::<ipc::Windows>().with_folder(&folder) {
		Some(label) => focus(app, &label),
		None => open_window(app, Some(folder)).map(drop),
	}
}

pub fn focus(app: &AppHandle, label: &str) -> tauri::Result<()> {
	if let Some(window) = app.get_webview_window(label) {
		window.unminimize()?;
		window.set_focus()?;
	}
	Ok(())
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
	let folder = window_config::startup_folder().expect("current folder is readable");
	// shortcut: macOS only (Unix socket). A second launch hands its folder to the running app.
	let socket = main.user_data_dir.join("tenacity.sock");
	// If the socket can't be bound (e.g. path over the 104-byte sun_path limit), run without single-instance.
	let listener = match launch::claim(&socket) {
		Ok(launch::Claim::First(listener)) => Some(listener),
		Ok(launch::Claim::Running(stream)) => {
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
	let roots: std::sync::Arc<[std::path::PathBuf]> = main.protocol_roots().into();

	tauri::Builder::default()
		.plugin(tauri_plugin_dialog::init())
		.manage(ipc::Windows::default())
		.manage(std::sync::Arc::new(services::pty_host::Channel::new(main.app_root.clone())))
		.manage(main)
		// Async: on macOS a sync handler runs on the main thread, and dev loads thousands of modules.
		.register_asynchronous_uri_scheme_protocol("vscode-file", move |_ctx, request, responder| {
			let roots = roots.clone();
			tauri::async_runtime::spawn_blocking(move || responder.respond(protocol::handle(request, &roots)));
		})
		.invoke_handler(tauri::generate_handler![ipc::vscode_hello, ipc::vscode_message, ipc::vscode_invoke, ipc::vscode_send])
		.manage(services::lifecycle::Lifecycle::default())
		.manage(services::url::Urls::default())
		.on_window_event(|window, event| {
			match event {
				tauri::WindowEvent::CloseRequested { api, .. } => services::lifecycle::on_close_requested(window.app_handle(), window.label(), api),
				tauri::WindowEvent::Focused(true) => window.state::<ipc::Windows>().set_focused(window.label()),
				_ => {}
			}
			window.state::<std::sync::Arc<services::native_host::NativeHost>>().on_window_event(window, event);
			// After nativeHost, which still needs the window's id.
			if let tauri::WindowEvent::Destroyed = event {
				window.state::<ipc::Windows>().remove(window.label());
				// A veto round waiting on this window's answer sees a veto instead of hanging.
				window.state::<services::lifecycle::Lifecycle>().reset(window.label());
			}
		})
		.setup(move |app| {
			app.manage(services::native_host::NativeHost::new(app.handle().clone()));
			app.manage(services::menubar::Menubar::new(app.handle().clone()));
			app.on_menu_event(|app, event| app.state::<std::sync::Arc<services::menubar::Menubar>>().on_click(event.id().as_ref()));
			open_window(app.handle(), folder)?;
			let handle = app.handle().clone();
			if let Some(listener) = listener {
				launch::serve(listener, move |folder| {
					// Upstream: a folder opens in a new window (or focuses the window that has it open); none focuses the last window.
					let result = match folder {
						Some(folder) => open_folder(&handle, folder),
						None => handle.state::<ipc::Windows>().focused().map_or(Ok(()), |label| focus(&handle, &label)),
					};
					if let Err(e) = result {
						eprintln!("Tenacity: cannot open the launched folder: {e}");
					}
				});
			}
			Ok(())
		})
		.build(tauri::generate_context!())
		.expect("error while building Tenacity OSS")
		.run(|app, event| {
			#[cfg(target_os = "macos")] // shortcut: macOS only, Finder/Dock open events
			match &event {
				tauri::RunEvent::Opened { urls } => services::open_files::open_urls(app, urls),
				// Upstream `app.on('activate')`: a Dock click with no visible window opens an empty one.
				tauri::RunEvent::Reopen { has_visible_windows: false, .. } => {
					if let Err(e) = open_window(app, None) {
						eprintln!("Tenacity: cannot open a window: {e}");
					}
				}
				_ => {}
			}
			if let tauri::RunEvent::ExitRequested { code, api, .. } = event {
				services::lifecycle::on_exit_requested(app, code, &api);
			}
		});
}
