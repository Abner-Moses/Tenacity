//! Tenacity main process. Replaces VS Code's Electron main process
//! (`src/vs/code/electron-main`) with Rust: it opens workbench windows, serves the app's files,
//! and answers the workbench's IPC.

mod ipc;
mod launch;
#[cfg(target_os = "macos")]
mod macos;
mod protocol;
mod services;
mod session;
mod shell_env;
mod webview_server;
mod window_config;
mod windows;

use std::path::PathBuf;

use tauri::Manager;

// Other services use these as `crate::open_window` and so on.
use windows::{Windows, focus, open_folder, open_launch, open_window, open_window_with};

/// Where `out/`, `extensions/` and `node_modules/` live.
/// `TENACITY_APP_ROOT`, else `<Resources>/app` in a bundle, else the repo checkout (dev).
fn app_root() -> PathBuf {
	// Overrides and the checkout path are for development only: a release build runs from its bundle
	// (and must not carry the build machine's path).
	#[cfg(debug_assertions)]
	let dev = std::env::var_os("TENACITY_APP_ROOT")
		.map(PathBuf::from)
		.or_else(|| services::node::bundle_resources().map(|r| r.join("app")))
		.or_else(|| Some(PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("..")));
	#[cfg(not(debug_assertions))]
	let dev = services::node::bundle_resources().map(|r| r.join("app"));
	dev.expect("app files not found: run the bundled .app").canonicalize().expect("app root exists")
}

/// Node's name for the CPU architecture (`process.arch`).
fn node_arch() -> &'static str {
	match std::env::consts::ARCH {
		"aarch64" => "arm64",
		"x86_64" => "x64",
		arch => arch,
	}
}

pub fn run() {
	if window_config::DEV {
		// SAFETY: no other threads exist yet. Like upstream's scripts/code.sh, so the workbench and
		// the Node processes it starts know they run out of sources.
		unsafe { std::env::set_var("VSCODE_DEV", "1") };
	}
	#[cfg(target_os = "macos")]
	macos::ignore_saved_windows();
	let root = app_root();
	let main = window_config::Main::new(root.clone()).expect("user data folder is writable");
	let launch = launch::parse_args(std::env::args().skip(1)).expect("current folder is readable");
	// shortcut: macOS only (Unix socket). A second launch hands its folder to the running app.
	let socket = main.user_data_dir.join("tenacity.sock");
	// If the socket can't be bound (e.g. path over the 104-byte sun_path limit), run without single-instance.
	let listener = match launch::claim(&socket) {
		Ok(launch::Claim::First(listener)) => Some(listener),
		Ok(launch::Claim::Running(stream)) => {
			if let Err(e) = launch::send(stream, &launch) {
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
		.plugin(tauri_plugin_updater::Builder::new().build())
		.manage(Windows::default())
		.manage(std::sync::Arc::new(services::message_port::Ports::default()))
		.manage(services::shared_process::SharedProcess::default())
		.manage(std::sync::Arc::new(services::pty_host::Channel::new(main.app_root.clone())))
		.manage(main)
		// Async: on macOS a sync handler runs on the main thread, and dev loads thousands of modules.
		.register_asynchronous_uri_scheme_protocol("vscode-file", move |_ctx, request, responder| {
			let roots = roots.clone();
			tauri::async_runtime::spawn_blocking(move || responder.respond(protocol::handle(request, &roots)));
		})
		.invoke_handler(tauri::generate_handler![ipc::vscode_hello, ipc::vscode_message, ipc::vscode_invoke, ipc::vscode_send, services::message_port::vscode_port_open, services::message_port::vscode_port_send])
		.manage(services::lifecycle::Lifecycle::default())
		.manage(services::url::Urls::default())
		.manage(services::open_files::Early::default())
		.on_window_event(|window, event| {
			match event {
				tauri::WindowEvent::CloseRequested { api, .. } => services::lifecycle::on_close_requested(window.app_handle(), window.label(), api),
				tauri::WindowEvent::Focused(true) => window.state::<Windows>().set_focused(window.label()),
				_ => {}
			}
			window.state::<std::sync::Arc<services::native_host::NativeHost>>().on_window_event(window, event);
			// After nativeHost, which still needs the window's id.
			if let tauri::WindowEvent::Destroyed = event {
				window.state::<Windows>().remove(window.label());
				// A veto round waiting on this window's answer sees a veto instead of hanging.
				window.state::<services::lifecycle::Lifecycle>().reset(window.label());
			}
			// Also outside a quit, so a crash keeps the session.
			if matches!(event, tauri::WindowEvent::Focused(_) | tauri::WindowEvent::Destroyed) {
				services::lifecycle::save_session(window.app_handle());
			}
		})
		.setup(move |app| {
			#[cfg(target_os = "macos")]
			macos::dock_quit::install(app.handle());
			app.manage(services::native_host::NativeHost::new(app.handle().clone()));
			app.manage(services::menubar::Menubar::new(app.handle().clone()));
			app.manage(services::update::Channel::new(app.handle().clone(), &app.state::<window_config::Main>().product));
			app.on_menu_event(|app, event| app.state::<std::sync::Arc<services::menubar::Menubar>>().on_click(event.id().as_ref()));
			// Like upstream, the last session comes back only when the command line names nothing to open.
			let mut session = if launch.folder.is_none() && launch.files.is_empty() { app.state::<window_config::Main>().saved_session() } else { Vec::new() };
			let last = session.pop().or(launch.folder.clone());
			for folder in session {
				open_window(app.handle(), Some(folder))?;
			}
			open_window_with(app.handle(), last, launch.ipaths())?;
			services::open_files::setup_done(app.handle());
			let handle = app.handle().clone();
			if let Some(listener) = listener {
				launch::serve(listener, move |launch| {
					// Upstream: a folder opens in a new window (or focuses the window that has it open); none focuses the last window.
					if let Err(e) = open_launch(&handle, launch) {
						eprintln!("Tenacity: cannot open the launched folder: {e}");
					}
				});
			}
			Ok(())
		})
		.build(tauri::generate_context!())
		.expect("error while building Tenacity")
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
