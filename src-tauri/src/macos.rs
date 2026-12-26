//! The two AppKit hooks Tauri has no API for.

/// We reopen the windows ourselves (`saved_session`). Without this, the start after a crash or force quit stops at AppKit's
/// "unexpectedly quit while reopening windows" alert, before `setup` runs and any window exists.
/// `registerDefaults:` lasts for this run only; a value the user sets themselves still wins.
// shortcut: macOS only, AppKit window restoration.
pub fn ignore_saved_windows() {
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
pub mod dock_quit {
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
