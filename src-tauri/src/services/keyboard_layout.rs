//! `keyboardLayout` channel. Port of `KeyboardLayoutMainService`
//! (`platform/keyboardLayout/electron-main/keyboardLayoutMainService.ts`), whose `native-keymap`
//! module read the mac layout through Text Input Sources and `UCKeyTranslate`; this does the same.
// shortcut: macOS only, TIS / UCKeyTranslate. Windows and Linux need their own readers.

use std::ffi::{CStr, c_char, c_void};

use futures::channel::oneshot;
use futures::future::{BoxFuture, FutureExt, ready};
use futures::stream::StreamExt;
use serde_json::{Map, Value as Json, json};
use tauri::AppHandle;
use vscode_ipc::{CallError, EventStream, ServerChannel, Value};

type CFRef = *const c_void;

#[link(name = "Carbon", kind = "framework")]
unsafe extern "C" {
	fn TISCopyCurrentKeyboardLayoutInputSource() -> CFRef;
	fn TISCopyCurrentASCIICapableKeyboardLayoutInputSource() -> CFRef;
	fn TISGetInputSourceProperty(source: CFRef, key: CFRef) -> CFRef;
	static kTISPropertyUnicodeKeyLayoutData: CFRef;
	static kTISPropertyInputSourceID: CFRef;
	static kTISPropertyLocalizedName: CFRef;
	static kTISPropertyInputSourceLanguages: CFRef;
	fn LMGetKbdType() -> u8;
	fn UCKeyTranslate(layout: *const u8, key_code: u16, action: u16, modifiers: u32, kbd_type: u32, options: u32, dead_key_state: *mut u32, max_len: usize, actual_len: *mut usize, out: *mut u16) -> i32;
}

#[link(name = "CoreFoundation", kind = "framework")]
unsafe extern "C" {
	fn CFRelease(cf: CFRef);
	fn CFDataGetBytePtr(data: CFRef) -> *const u8;
	fn CFArrayGetCount(array: CFRef) -> isize;
	fn CFArrayGetValueAtIndex(array: CFRef, index: isize) -> CFRef;
	fn CFStringGetCString(s: CFRef, buf: *mut c_char, size: isize, encoding: u32) -> u8;
}

const K_UC_KEY_ACTION_DOWN: u16 = 0;
const SPACE_KEY: u16 = 49;
const UTF8: u32 = 0x0800_0100;
// `UCKeyTranslate` modifier states are the Carbon modifier bits shifted right by 8.
const SHIFT: u32 = 0x02;
const OPTION: u32 = 0x08;

/// DOM `KeyboardEvent.code` to macOS virtual key code (`HIToolbox/Events.h`).
const KEYS: &[(&str, u16)] = &[
	("KeyA", 0), ("KeyS", 1), ("KeyD", 2), ("KeyF", 3), ("KeyH", 4), ("KeyG", 5), ("KeyZ", 6), ("KeyX", 7), ("KeyC", 8), ("KeyV", 9),
	("IntlBackslash", 10), ("KeyB", 11), ("KeyQ", 12), ("KeyW", 13), ("KeyE", 14), ("KeyR", 15), ("KeyY", 16), ("KeyT", 17),
	("Digit1", 18), ("Digit2", 19), ("Digit3", 20), ("Digit4", 21), ("Digit6", 22), ("Digit5", 23), ("Equal", 24), ("Digit9", 25),
	("Digit7", 26), ("Minus", 27), ("Digit8", 28), ("Digit0", 29), ("BracketRight", 30), ("KeyO", 31), ("KeyU", 32), ("BracketLeft", 33),
	("KeyI", 34), ("KeyP", 35), ("Enter", 36), ("KeyL", 37), ("KeyJ", 38), ("Quote", 39), ("KeyK", 40), ("Semicolon", 41),
	("Backslash", 42), ("Comma", 43), ("Slash", 44), ("KeyN", 45), ("KeyM", 46), ("Period", 47), ("Tab", 48), ("Space", 49),
	("Backquote", 50), ("Backspace", 51), ("Escape", 53), ("MetaRight", 54), ("MetaLeft", 55), ("ShiftLeft", 56), ("CapsLock", 57),
	("AltLeft", 58), ("ControlLeft", 59), ("ShiftRight", 60), ("AltRight", 61), ("ControlRight", 62),
	("F17", 64), ("NumpadDecimal", 65), ("NumpadMultiply", 67), ("NumpadAdd", 69), ("NumLock", 71),
	("AudioVolumeUp", 72), ("AudioVolumeDown", 73), ("AudioVolumeMute", 74), ("NumpadDivide", 75), ("NumpadEnter", 76),
	("NumpadSubtract", 78), ("F18", 79), ("F19", 80), ("NumpadEqual", 81), ("Numpad0", 82), ("Numpad1", 83), ("Numpad2", 84),
	("Numpad3", 85), ("Numpad4", 86), ("Numpad5", 87), ("Numpad6", 88), ("Numpad7", 89), ("F20", 90), ("Numpad8", 91), ("Numpad9", 92),
	("IntlYen", 93), ("IntlRo", 94), ("NumpadComma", 95), ("F5", 96), ("F6", 97), ("F7", 98), ("F3", 99), ("F8", 100), ("F9", 101),
	("F11", 103), ("KanaMode", 104), ("F13", 105), ("F16", 106), ("F14", 107), ("F10", 109), ("ContextMenu", 110), ("F12", 111),
	("F15", 113), ("Insert", 114), ("Home", 115), ("PageUp", 116), ("Delete", 117), ("F4", 118), ("End", 119), ("F2", 120),
	("PageDown", 121), ("F1", 122), ("ArrowLeft", 123), ("ArrowRight", 124), ("ArrowDown", 125), ("ArrowUp", 126),
];

/// One key in one modifier state: the typed character and whether it starts a dead-key sequence.
/// Non-printing results (control characters, function-key private-use) give "", like native-keymap.
unsafe fn translate(layout: *const u8, key: u16, modifiers: u32) -> (String, bool) {
	unsafe {
		let kbd = LMGetKbdType() as u32;
		let (mut state, mut len, mut buf) = (0u32, 0usize, [0u16; 4]);
		let status = UCKeyTranslate(layout, key, K_UC_KEY_ACTION_DOWN, modifiers, kbd, 0, &mut state, buf.len(), &mut len, buf.as_mut_ptr());
		if status != 0 {
			return (String::new(), false);
		}
		let dead = state != 0;
		if dead {
			// A dead key types nothing yet; the character it shows is what Space gives next.
			let mut state2 = state;
			if UCKeyTranslate(layout, SPACE_KEY, K_UC_KEY_ACTION_DOWN, 0, kbd, 0, &mut state2, buf.len(), &mut len, buf.as_mut_ptr()) != 0 {
				return (String::new(), true);
			}
		}
		let text = String::from_utf16_lossy(&buf[..len.min(buf.len())]);
		let printable = text.chars().all(|c| !c.is_control() && !('\u{F700}'..='\u{F8FF}').contains(&c));
		(if printable { text } else { String::new() }, dead)
	}
}

unsafe fn cf_string(s: CFRef) -> String {
	if s.is_null() {
		return String::new();
	}
	let mut buf = [0 as c_char; 256];
	unsafe {
		if CFStringGetCString(s, buf.as_mut_ptr(), buf.len() as isize, UTF8) == 0 {
			return String::new();
		}
		CStr::from_ptr(buf.as_ptr()).to_string_lossy().into_owned()
	}
}

/// `{ keyboardLayoutInfo, keyboardMapping }` for the current layout; `None` if the layout has no
/// `uchr` data (some input methods) even after falling back to the ASCII-capable layout.
fn read() -> Option<Json> {
	unsafe {
		let mut source = TISCopyCurrentKeyboardLayoutInputSource();
		let mut data = if source.is_null() { std::ptr::null() } else { TISGetInputSourceProperty(source, kTISPropertyUnicodeKeyLayoutData) };
		if data.is_null() {
			if !source.is_null() {
				CFRelease(source);
			}
			source = TISCopyCurrentASCIICapableKeyboardLayoutInputSource();
			data = if source.is_null() { std::ptr::null() } else { TISGetInputSourceProperty(source, kTISPropertyUnicodeKeyLayoutData) };
		}
		if source.is_null() || data.is_null() {
			if !source.is_null() {
				CFRelease(source);
			}
			return None;
		}
		let layout = CFDataGetBytePtr(data);
		let langs = TISGetInputSourceProperty(source, kTISPropertyInputSourceLanguages);
		let lang = if langs.is_null() || CFArrayGetCount(langs) == 0 { String::new() } else { cf_string(CFArrayGetValueAtIndex(langs, 0)) };
		let info = json!({
			"id": cf_string(TISGetInputSourceProperty(source, kTISPropertyInputSourceID)),
			"lang": lang,
			"localizedName": cf_string(TISGetInputSourceProperty(source, kTISPropertyLocalizedName)),
		});
		let mut mapping = Map::new();
		for &(code, key) in KEYS {
			let (value, value_dead) = translate(layout, key, 0);
			let (shift, shift_dead) = translate(layout, key, SHIFT);
			let (alt, alt_dead) = translate(layout, key, OPTION);
			let (shift_alt, shift_alt_dead) = translate(layout, key, SHIFT | OPTION);
			mapping.insert(code.to_owned(), json!({
				"value": value, "valueIsDeadKey": value_dead,
				"withShift": shift, "withShiftIsDeadKey": shift_dead,
				"withAltGr": alt, "withAltGrIsDeadKey": alt_dead,
				"withShiftAltGr": shift_alt, "withShiftAltGrIsDeadKey": shift_alt_dead,
			}));
		}
		// `data` belongs to `source`: release only after the last use.
		CFRelease(source);
		Some(json!({ "keyboardLayoutInfo": info, "keyboardMapping": mapping }))
	}
}

pub struct Channel(pub AppHandle);

impl ServerChannel for Channel {
	fn call(&self, _ctx: &str, command: &str, _arg: Value) -> BoxFuture<'static, Result<Value, CallError>> {
		match command {
			"getKeyboardLayoutData" => {
				let (tx, rx) = oneshot::channel();
				// TIS must run on the main thread (Apple's rule; it may abort elsewhere). The test reads off it and passes, but the app must not rely on that.
				if self.0.run_on_main_thread(move || { let _ = tx.send(read()); }).is_err() {
					return ready(Err(CallError::message("Cannot read the keyboard layout"))).boxed();
				}
				async move {
					match rx.await {
						Ok(Some(data)) => Ok(Value::from_json(data)),
						_ => Err(CallError::message("Cannot read the keyboard layout")),
					}
				}
				.boxed()
			}
			_ => ready(Err(CallError::message(format!("Call not found: {command}")))).boxed(),
		}
	}

	fn listen(&self, _ctx: &str, event: &str, _arg: Value) -> Result<EventStream, CallError> {
		match event {
			// shortcut: never fires, so a layout switch needs a window reload to take effect.
			// Upgrade: observe `kTISNotificationSelectedKeyboardInputSourceChanged` (distributed
			// notification center) and push `read()` like native-keymap's listener.
			"onDidChangeKeyboardLayout" => Ok(futures::stream::pending().boxed()),
			_ => Err(CallError::message(format!("Event not found: {event}"))),
		}
	}
}

#[cfg(test)]
mod tests {
	use super::*;

	#[test]
	fn maps_every_key() {
		let data = read().expect("a keyboard layout");
		let map = data["keyboardMapping"].as_object().unwrap();
		assert_eq!(map.len(), KEYS.len());
		let a = map["KeyA"]["value"].as_str().unwrap();
		assert!(a.chars().count() == 1 && a.chars().all(char::is_lowercase), "KeyA = {a:?}");
		assert_eq!(map["Enter"]["value"], "");
		assert!(!data["keyboardLayoutInfo"]["id"].as_str().unwrap().is_empty());
	}
}
