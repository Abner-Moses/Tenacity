//! The macOS pasteboard: text through pbcopy / pbpaste, and Edit > Paste.

use vscode_ipc::CallError;

use super::super::failed;

/// Electron's `webContents.paste()`: `[NSApp sendAction:@selector(paste:) to:nil from:nil]`, which the
/// key window's first responder (the focused WKWebView) handles like Edit > Paste. Main thread only.
// shortcut: macOS only.
pub fn trigger_paste() {
	use objc2::runtime::AnyObject;
	use objc2::{class, msg_send, sel};
	let nil: *mut AnyObject = std::ptr::null_mut();
	// SAFETY: plain AppKit calls with the documented signatures; NSApplication exists in a Tauri app.
	unsafe {
		let app: *mut AnyObject = msg_send![class!(NSApplication), sharedApplication];
		let _: bool = msg_send![app, sendAction: sel!(paste:), to: nil, from: nil];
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
