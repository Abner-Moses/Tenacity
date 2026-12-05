//! `menubar` channel. Port of `MenubarMainService` + the macOS part of `Menubar`
//! (`platform/menubar/electron-main`): the window sends `updateMenubar(windowId, IMenubarData)`
//! and main rebuilds the native menu bar. Clicking an item sends `vscode:runAction`
//! `{ id, from: 'menu' }` to the window.
// shortcut: macOS only, this is the app-wide macOS menu bar; Windows/Linux use the custom
// title bar menu, so nothing to port there until Windows starts.

use std::sync::{Arc, Mutex};

use futures::future::{BoxFuture, FutureExt, ready};
use serde_json::Value as Json;
use tauri::ipc::{Channel as IpcChannel, InvokeResponseBody};
use tauri::menu::{CheckMenuItemBuilder, Menu, MenuItemBuilder, PredefinedMenuItem, Submenu};
use tauri::{AppHandle, Wry};
use vscode_ipc::{CallError, EventStream, ServerChannel, Value};

/// Prefix of our menu item ids, so clicks on predefined items (About, Quit, ...) are ignored.
const ID_PREFIX: &str = "cmd:";

/// Shared state: the app, and the window's event channel (set by each `vscode:hello`).
pub struct Menubar {
	app: AppHandle,
	window: Mutex<Option<IpcChannel<InvokeResponseBody>>>,
}

impl Menubar {
	pub fn new(app: AppHandle) -> Arc<Self> {
		Arc::new(Self { app, window: Mutex::default() })
	}

	pub fn set_window(&self, channel: IpcChannel<InvokeResponseBody>) {
		*self.window.lock().unwrap() = Some(channel);
	}

	/// Called from `App::on_menu_event`.
	pub fn on_click(&self, id: &str) {
		let Some(command) = id.strip_prefix(ID_PREFIX) else { return };
		// shortcut: one window, so the click goes to it (upstream picks the focused window).
		if let Some(window) = self.window.lock().unwrap().as_ref() {
			let event = serde_json::json!({ "channel": "vscode:runAction", "args": [{ "id": command, "from": "menu" }] });
			let _ = window.send(InvokeResponseBody::Json(event.to_string()));
		}
	}

	fn update(&self, data: Json) {
		let app = self.app.clone();
		// Menus must be built on the main thread.
		let _ = self.app.run_on_main_thread(move || {
			if let Err(e) = build(&app, &data).and_then(|menu| app.set_menu(menu)) {
				eprintln!("Tenacity: cannot update the menu bar: {e}");
			}
		});
	}
}

fn build(app: &AppHandle, data: &Json) -> tauri::Result<Menu<Wry>> {
	let menu = Menu::new(app)?;
	// The standard macOS app menu; upstream builds the same one.
	let app_menu = Submenu::with_items(
		app,
		&app.package_info().name,
		true,
		&[
			&PredefinedMenuItem::about(app, None, None)?,
			&PredefinedMenuItem::separator(app)?,
			&PredefinedMenuItem::services(app, None)?,
			&PredefinedMenuItem::separator(app)?,
			&PredefinedMenuItem::hide(app, None)?,
			&PredefinedMenuItem::hide_others(app, None)?,
			&PredefinedMenuItem::show_all(app, None)?,
			&PredefinedMenuItem::separator(app)?,
			&PredefinedMenuItem::quit(app, None)?,
		],
	)?;
	menu.append(&app_menu)?;
	// shortcut: top-level menus use upstream's fixed order and English titles (the data's keys);
	// upstream localizes them. Revisit with localization.
	for key in ["File", "Edit", "Selection", "View", "Go", "Run", "Terminal", "Window", "Help"] {
		let Some(items) = data["menus"][key]["items"].as_array() else { continue };
		let submenu = Submenu::new(app, key, true)?;
		fill(app, &submenu, items, &data["keybindings"])?;
		menu.append(&submenu)?;
	}
	Ok(menu)
}

fn fill(app: &AppHandle, submenu: &Submenu<Wry>, items: &[Json], keybindings: &Json) -> tauri::Result<()> {
	for item in items {
		let id = item["id"].as_str().unwrap_or_default();
		if id == "vscode.menubar.separator" {
			submenu.append(&PredefinedMenuItem::separator(app)?)?;
			continue;
		}
		let label = strip_mnemonic(item["label"].as_str().unwrap_or_default());
		if let Some(children) = item["submenu"]["items"].as_array() {
			let child = Submenu::new(app, label, true)?;
			fill(app, &child, children, keybindings)?;
			submenu.append(&child)?;
			continue;
		}
		// shortcut: "Open Recent" entries (they carry a `uri`) are skipped; they need the
		// workspaces channel and open-by-URI. Port them with the workspaces channel.
		if !item["uri"].is_null() {
			continue;
		}
		// Role items keep cut/copy/paste working in native text fields (upstream does the same).
		match id {
			"editor.action.clipboardCutAction" => submenu.append(&PredefinedMenuItem::cut(app, Some(&label))?)?,
			"editor.action.clipboardCopyAction" => submenu.append(&PredefinedMenuItem::copy(app, Some(&label))?)?,
			"editor.action.clipboardPasteAction" => submenu.append(&PredefinedMenuItem::paste(app, Some(&label))?)?,
			_ => {
				let enabled = item["enabled"].as_bool().unwrap_or(true);
				let key = &keybindings[id];
				let accelerator = if key["isNative"].as_bool().unwrap_or(true) { key["userSettingsLabel"].as_str().and_then(accelerator) } else { None };
				let menu_id = format!("{ID_PREFIX}{id}");
				let checked = item["checked"].as_bool();
				// A key tauri cannot parse fails the build: retry without the shortcut.
				let build = |accelerator: &Option<String>| -> tauri::Result<()> {
					if let Some(checked) = checked {
						let mut b = CheckMenuItemBuilder::with_id(&menu_id, &label).enabled(enabled).checked(checked);
						if let Some(a) = accelerator {
							b = b.accelerator(a);
						}
						submenu.append(&b.build(app)?)
					} else {
						let mut b = MenuItemBuilder::with_id(&menu_id, &label).enabled(enabled);
						if let Some(a) = accelerator {
							b = b.accelerator(a);
						}
						submenu.append(&b.build(app)?)
					}
				};
				if build(&accelerator).is_err() {
					build(&None)?;
				}
			}
		}
	}
	Ok(())
}

/// `mnemonicLabel` on macOS: drops `(&&x)` and `&&`.
fn strip_mnemonic(label: &str) -> String {
	let mut out = String::new();
	let mut rest = label;
	while let Some(c) = rest.chars().next() {
		if let Some(after) = rest.strip_prefix("(&&") {
			let mut it = after.chars();
			if let (Some(_), Some(')')) = (it.next(), it.next()) {
				rest = it.as_str();
				continue;
			}
		}
		if let Some(after) = rest.strip_prefix("&&") {
			rest = after;
			continue;
		}
		out.push(c);
		rest = &rest[c.len_utf8()..];
	}
	out
}

/// `userSettingsLabel` (`shift+cmd+p`) → a Tauri accelerator string, or None for a chord.
/// shortcut: other keys are passed through upper-cased; ones tauri rejects get no menu shortcut
/// (see `fill`), the workbench's own keybinding still works.
fn accelerator(label: &str) -> Option<String> {
	if label.contains(' ') {
		return None;
	}
	let parts: Vec<String> = label
		.split('+')
		.map(|p| match p {
			"cmd" | "meta" => "Cmd".into(),
			"ctrl" => "Ctrl".into(),
			"alt" => "Alt".into(),
			"shift" => "Shift".into(),
			"escape" => "Esc".into(),
			"uparrow" => "Up".into(),
			"downarrow" => "Down".into(),
			"leftarrow" => "Left".into(),
			"rightarrow" => "Right".into(),
			k => {
				let mut c = k.chars();
				c.next().map(|f| f.to_uppercase().chain(c).collect()).unwrap_or_default()
			}
		})
		.collect();
	Some(parts.join("+"))
}

pub struct Channel(pub Arc<Menubar>);

impl ServerChannel for Channel {
	fn call(&self, _ctx: &str, command: &str, arg: Value) -> BoxFuture<'static, Result<Value, CallError>> {
		let result = match command {
			"updateMenubar" => {
				self.0.update(arg.into_json()[1].clone());
				Ok(Value::Undefined)
			}
			_ => Err(CallError::message(format!("Call not found: {command}"))),
		};
		ready(result).boxed()
	}

	fn listen(&self, _ctx: &str, event: &str, _arg: Value) -> Result<EventStream, CallError> {
		Err(CallError::message(format!("Event not found: {event}")))
	}
}

#[cfg(test)]
mod tests {
	use super::*;

	#[test]
	fn mnemonics() {
		assert_eq!(strip_mnemonic("&&File"), "File");
		assert_eq!(strip_mnemonic("Открыть (&&O)"), "Открыть ");
		assert_eq!(strip_mnemonic("a & b"), "a & b");
	}

	#[test]
	fn accelerators() {
		assert_eq!(accelerator("shift+cmd+p").as_deref(), Some("Shift+Cmd+P"));
		assert_eq!(accelerator("cmd+k cmd+s"), None);
		assert_eq!(accelerator("alt+cmd+uparrow").as_deref(), Some("Alt+Cmd+Up"));
	}
}
