//! Tenacity main process. Replaces VS Code's Electron main process
//! (`src/vs/code/electron-main`) with Rust: it opens workbench windows, serves the app's files,
//! and answers the workbench's IPC.

mod ipc;
mod launch;
mod protocol;
mod services;
mod shell_env;
mod webview_server;
mod window_config;

use std::path::PathBuf;

use tauri::{AppHandle, Manager, WebviewUrl, WebviewWindowBuilder};

const PRELOAD: &str = include_str!("../../preload/preload.js");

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
	open_window_with(app, folder, Vec::new())
}

/// Like `open_window`, and the window opens `files` (`IPath`s) at startup.
pub fn open_window_with(app: &AppHandle, folder: Option<PathBuf>, files: Vec<serde_json::Value>) -> tauri::Result<String> {
	let (label, id) = app.state::<ipc::Windows>().add(folder, files);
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
				handle.state::<ipc::Windows>().remove(&l);
			}
		}
	});
	if let Err(e) = queued {
		app.state::<ipc::Windows>().remove(&label);
		return Err(e);
	}
	Ok(label)
}

/// Like upstream: a folder already open in a window focuses that window, else it opens in a new one.
pub fn open_folder(app: &AppHandle, folder: PathBuf) -> tauri::Result<()> {
	open_launch(app, window_config::Launch { folder: Some(folder), files: Vec::new() })
}

/// A command line from this or a second launch: the folder as in `open_folder`, its files in that window; without a
/// folder, files open in the focused window.
fn open_launch(app: &AppHandle, launch: window_config::Launch) -> tauri::Result<()> {
	let windows = app.state::<ipc::Windows>();
	let files = launch.ipaths();
	let Some(folder) = launch.folder else {
		return match (launch.files.is_empty(), windows.focused()) {
			// shortcut: a window that has not connected yet drops the event; fine for a window the user already sees.
			(false, Some(_)) => {
				windows.send_focused(&services::native_host::ipaths_event(files));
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
				windows.send_to(&label, &services::native_host::ipaths_event(files));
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

pub fn run() {
	if window_config::DEV {
		// SAFETY: no other threads exist yet. Like upstream's scripts/code.sh, so the workbench and
		// the Node processes it starts know they run out of sources.
		unsafe { std::env::set_var("VSCODE_DEV", "1") };
	}
	#[cfg(target_os = "macos")]
	ignore_saved_windows();
	let root = app_root();
	let main = window_config::Main::new(root.clone()).expect("user data folder is writable");
	let launch = window_config::parse_args(std::env::args().skip(1)).expect("current folder is readable");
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
		.manage(ipc::Windows::default())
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
			// Also outside a quit, so a crash keeps the session.
			if matches!(event, tauri::WindowEvent::Focused(_) | tauri::WindowEvent::Destroyed) {
				services::lifecycle::save_session(window.app_handle());
			}
		})
		.setup(move |app| {
			#[cfg(target_os = "macos")]
			dock_quit::install(app.handle());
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

/// We reopen the windows ourselves (`saved_session`). Without this, the start after a crash or force quit stops at AppKit's
/// "unexpectedly quit while reopening windows" alert, before `setup` runs and any window exists.
/// `registerDefaults:` lasts for this run only; a value the user sets themselves still wins.
// shortcut: macOS only, AppKit window restoration.
#[cfg(target_os = "macos")]
fn ignore_saved_windows() {
	use objc2::runtime::{AnyObject, Bool};
	use objc2::{class, msg_send};
	// SAFETY: plain Foundation calls with the documented signatures; the key is a NUL-terminated literal.
	unsafe {
		let key: *mut AnyObject = msg_send![class!(NSString), stringWithUTF8String: c"ApplePersistenceIgnoreState".as_ptr()];
		let yes: *mut AnyObject = msg_send![class!(NSNumber), numberWithBool: Bool::YES];
		let values: *mut AnyObject = msg_send![class!(NSDictionary), dictionaryWithObject: yes, forKey: key];
		let defaults: *mut AnyObject = msg_send![class!(NSUserDefaults), standardUserDefaults];
		let _: () = msg_send![defaults, registerDefaults: values];
	}
}

/// Dock Quit, logout, shutdown and AppleScript `quit` go through `-[NSApp terminate:]`. tao's delegate
/// has no `applicationShouldTerminate:`, so AppKit would terminate at once and skip the unsaved-changes
/// veto. This adds the method: it cancels the terminate and asks for `app.exit(0)`, which runs the veto
/// (`ExitRequested`, lifecycle.rs) and then stops the event loop (tao uses `NSApp.stop`, not `terminate:`).
// shortcut: macOS only, tao has no applicationShouldTerminate:. Always NSTerminateCancel, so on logout/restart/shutdown macOS aborts
// the logout (the user logs out again after Tenacity quits); upgrade: NSTerminateLater + replyToApplicationShouldTerminate: from lifecycle's allow-exit path.
#[cfg(target_os = "macos")]
mod dock_quit {
	use std::sync::OnceLock;

	use objc2::runtime::{AnyClass, AnyObject, Imp, Sel};
	use objc2::{class, msg_send, sel};

	static APP: OnceLock<tauri::AppHandle> = OnceLock::new();
	const NS_TERMINATE_CANCEL: usize = 0;

	extern "C-unwind" fn should_terminate(_this: &AnyObject, _cmd: Sel, _sender: *mut AnyObject) -> usize {
		if let Some(app) = APP.get() {
			app.exit(0);
		}
		NS_TERMINATE_CANCEL
	}

	pub fn install(app: &tauri::AppHandle) {
		if APP.set(app.clone()).is_err() {
			return;
		}
		let Some(class) = AnyClass::get(c"TaoAppDelegateParent") else {
			eprintln!("Tenacity: tao's app delegate class is missing; Dock Quit skips the unsaved-changes check");
			return;
		};
		// SAFETY: the signature matches `- (NSApplicationTerminateReply)applicationShouldTerminate:(NSApplication *)sender`
		// (NSUInteger return, "Q@:@"). Runs on the main thread in setup.
		unsafe {
			let imp: Imp = std::mem::transmute(should_terminate as extern "C-unwind" fn(_, _, _) -> _);
			let added = objc2::ffi::class_addMethod(class as *const AnyClass as *mut AnyClass, sel!(applicationShouldTerminate:), imp, c"Q@:@".as_ptr());
			if !added.as_bool() {
				eprintln!("Tenacity: tao's app delegate already has applicationShouldTerminate:; Dock Quit skips the unsaved-changes check");
				return;
			}
			// AppKit may cache which delegate methods exist when the delegate is set: set it again.
			let ns_app: *mut AnyObject = msg_send![class!(NSApplication), sharedApplication];
			let delegate: *mut AnyObject = msg_send![ns_app, delegate];
			let _: () = msg_send![ns_app, setDelegate: delegate];
		}
	}
}
