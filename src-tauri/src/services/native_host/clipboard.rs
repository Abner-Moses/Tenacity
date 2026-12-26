//! The macOS pasteboard: text through pbcopy / pbpaste, and Edit > Paste.

use vscode_ipc::CallError;

use super::super::failed;

/// Electron's `webContents.paste()`: `[NSApp sendAction:@selector(paste:) to:nil from:nil]`, which the
/// key window's first responder (the focused WKWebView) handles like Edit > Paste. Main thread only.
// shortcut: macOS only, raw libobjc calls (kept instead of objc2, which tauri pulls in, to avoid an extra direct dependency).
pub fn trigger_paste() {
	use std::ffi::{c_char, c_void};
	type Id = *mut c_void;
	#[link(name = "objc")]
	unsafe extern "C" {
		fn objc_getClass(name: *const c_char) -> Id;
		fn sel_registerName(name: *const c_char) -> Id;
		fn objc_msgSend();
	}
	// SAFETY: objc_msgSend is cast to each message's exact signature; NSApplication exists in a Tauri app.
	unsafe {
		let send: unsafe extern "C" fn(Id, Id) -> Id = std::mem::transmute(objc_msgSend as unsafe extern "C" fn());
		let send_action: unsafe extern "C" fn(Id, Id, Id, Id, Id) -> i8 = std::mem::transmute(objc_msgSend as unsafe extern "C" fn());
		let app = send(objc_getClass(c"NSApplication".as_ptr()), sel_registerName(c"sharedApplication".as_ptr()));
		send_action(app, sel_registerName(c"sendAction:to:from:".as_ptr()), sel_registerName(c"paste:".as_ptr()), std::ptr::null_mut(), std::ptr::null_mut());
	}
}

// LANG: an app started from Finder has none, and pbcopy/pbpaste then use MacRoman instead of UTF-8.
pub fn pbpaste() -> String {
	std::process::Command::new("pbpaste").env("LANG", "en_US.UTF-8").output().map(|o| String::from_utf8_lossy(&o.stdout).into_owned()).unwrap_or_default()
}

pub fn pbcopy(text: &str) -> Result<(), CallError> {
	use std::io::Write;
	let mut child = std::process::Command::new("pbcopy").env("LANG", "en_US.UTF-8").stdin(std::process::Stdio::piped()).spawn().map_err(failed)?;
	child.stdin.take().unwrap().write_all(text.as_bytes()).map_err(failed)?;
	child.wait().map_err(failed)?;
	Ok(())
}
