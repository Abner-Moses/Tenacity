//! `menubar` channel. Port of `MenubarMainService` + the macOS part of `Menubar`
//! (`platform/menubar/electron-main`): the window sends `updateMenubar(windowId, IMenubarData)`
//! and main rebuilds the native menu bar. Clicking an item sends `vscode:runAction`
//! `{ id, from: 'menu' }` to the window.
// shortcut: macOS only, this is the app-wide macOS menu bar; Windows/Linux use the custom
// title bar menu, so nothing to port there until Windows starts.

use std::sync::Arc;

use futures::future::{BoxFuture, FutureExt, ready};
use serde_json::Value as Json;
use tauri::menu::{CheckMenuItemBuilder, Menu, MenuItemBuilder, PredefinedMenuItem, Submenu};
use tauri::{AppHandle, Manager, Wry};
use vscode_ipc::{CallError, EventStream, ServerChannel, Value};

/// Prefix of our menu item ids, so clicks on predefined items (About, Quit, ...) are ignored.
const ID_PREFIX: &str = "cmd:";
const KEYBINDING_PREFIX: &str = "kb:";
/// Open Recent items: `open:<path>` is a folder or `.code-workspace`, `file:<path>` a file.
const OPEN_PREFIX: &str = "open:";
const FILE_PREFIX: &str = "file:";

/// The event for a clicked item id: `cmd:<commandId>` runs the action, `kb:<userSettingsLabel>`
/// (an item with a native accelerator) dispatches the keybinding in the focused part.
/// shortcut: upstream does the keybinding dispatch only when the accelerator fired the item; muda
/// cannot tell a key press from a click, so a mouse click on such an item dispatches the same
/// keybinding to the focused part. Fine unless a command behaves differently by origin.
fn click_event(id: &str) -> Option<Json> {
	if let Some(command) = id.strip_prefix(ID_PREFIX) {
		return Some(serde_json::json!({ "channel": "vscode:runAction", "args": [{ "id": command, "from": "menu" }] }));
	}
	let label = id.strip_prefix(KEYBINDING_PREFIX)?;
	Some(serde_json::json!({ "channel": "vscode:runKeybinding", "args": [{ "userSettingsLabel": label }] }))
}

/// Commands that also work with no window open, by opening one (upstream's `fallbackMenuHandlers`).
const OPENS_WINDOW: [&str; 2] = ["workbench.action.newWindow", "workbench.action.files.newUntitledFile"];

/// The id of a command's menu item; `keybinding` is set when the item shows a native accelerator.
/// `OPENS_WINDOW` commands keep their `cmd:` id: with no window, `on_click` must know the command.
fn menu_id(command: &str, keybinding: Option<&str>) -> String {
	match keybinding {
		Some(label) if !OPENS_WINDOW.contains(&command) => format!("{KEYBINDING_PREFIX}{label}"),
		_ => format!("{ID_PREFIX}{command}"),
	}
}

/// Shared state: the app (the window's event channel lives in `ipc::Windows`).
pub struct Menubar {
	app: AppHandle,
}

const QUIT_ID: &str = "tenacity.quit";

impl Menubar {
	pub fn new(app: AppHandle) -> Arc<Self> {
		Arc::new(Self { app })
	}

	/// Called from `App::on_menu_event`.
	pub fn on_click(&self, id: &str) {
		if id == QUIT_ID {
			// Raises RunEvent::ExitRequested, which runs the quit veto.
			self.app.exit(0);
			return;
		}
		let Some(label) = self.app.state::<crate::ipc::Windows>().focused() else {
			// The app outlives its last window (macOS). Like upstream, only a short list acts with no window:
			// new window / new untitled file open an empty window, Open Recent opens the entry in one.
			// shortcut: Open Recent files (`file:`) open an empty window without the file, and Open Folder/Workspace
			// pickers do nothing (upstream shows the picker); route them if users miss it.
			let new_window = id.strip_prefix(ID_PREFIX).is_some_and(|c| OPENS_WINDOW.contains(&c));
			if !(new_window || id.starts_with(OPEN_PREFIX) || id.starts_with(FILE_PREFIX)) || self.app.state::<crate::services::lifecycle::Lifecycle>().is_exiting() {
				return;
			}
			let folder = id.strip_prefix(OPEN_PREFIX).map(Into::into);
			if let Err(e) = crate::open_window(&self.app, folder) {
				eprintln!("Tenacity: cannot open a window: {e}");
			}
			return;
		};
		// Upstream main opens recent entries itself: the window that has it open, else the focused window.
		if let Some(path) = id.strip_prefix(OPEN_PREFIX) {
			if let Err(e) = self.app.state::<Arc<crate::services::native_host::NativeHost>>().open_in(&label, path.into(), true) {
				eprintln!("Tenacity: cannot open recent: {e}");
			}
			return;
		}
		if let Some(path) = id.strip_prefix(FILE_PREFIX) {
			let files = [serde_json::json!({ "fileUri": crate::window_config::file_uri(std::path::Path::new(path)) })];
			self.app.state::<crate::ipc::Windows>().send_focused(&serde_json::json!({ "channel": "vscode:openFiles", "args": [{ "filesToOpenOrCreate": files }] }));
			return;
		}
		let Some(event) = click_event(id) else { return };
		self.app.state::<crate::ipc::Windows>().send_focused(&event);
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
	let keybindings = &data["keybindings"];
	let app_menu = Submenu::new(app, &app.package_info().name, true)?;
	// About is a workbench action, like upstream (not the native panel).
	let about = serde_json::json!({ "id": "workbench.action.showAboutDialog", "label": format!("About {}", app.package_info().name) });
	fill(app, &app_menu, &[about], keybindings)?;
	if let Some(items) = data["menus"]["Preferences"]["items"].as_array() {
		app_menu.append(&PredefinedMenuItem::separator(app)?)?;
		let preferences = Submenu::new(app, "Preferences", true)?;
		fill(app, &preferences, items, keybindings)?;
		app_menu.append(&preferences)?;
	}
	for item in [
		&PredefinedMenuItem::separator(app)? as &dyn tauri::menu::IsMenuItem<Wry>,
		&PredefinedMenuItem::services(app, None)?,
		&PredefinedMenuItem::separator(app)?,
		&PredefinedMenuItem::hide(app, None)?,
		&PredefinedMenuItem::hide_others(app, None)?,
		&PredefinedMenuItem::show_all(app, None)?,
		&PredefinedMenuItem::separator(app)?,
		// shortcut: macOS only, the Dock's Quit and logout reach the veto through `dock_quit` in lib.rs.
		&MenuItemBuilder::with_id(QUIT_ID, format!("Quit {}", app.package_info().name)).accelerator("CmdOrCtrl+Q").build(app)?,
	] {
		app_menu.append(item)?;
	}
	menu.append(&app_menu)?;
	// shortcut: top-level menus use upstream's fixed order and English titles (the data's keys);
	// upstream localizes them. Revisit with localization.
	for key in ["File", "Edit", "Selection", "View", "Go", "Run", "Terminal", "Window", "Help"] {
		let items = data["menus"][key]["items"].as_array();
		// The Window menu is always drawn (upstream `setMacWindowMenu`), then the workbench's items.
		if items.is_none() && key != "Window" {
			continue;
		}
		let submenu = Submenu::new(app, key, true)?;
		if key == "Window" {
			submenu.append(&PredefinedMenuItem::minimize(app, None)?)?;
			submenu.append(&PredefinedMenuItem::maximize(app, None)?)?;
			submenu.append(&PredefinedMenuItem::separator(app)?)?;
			submenu.append(&PredefinedMenuItem::bring_all_to_front(app, None)?)?;
		}
		fill(app, &submenu, items.map_or(&[][..], Vec::as_slice), keybindings)?;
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
		// "Open Recent" entries carry a `uri`; clicks are handled by `on_click`.
		if !item["uri"].is_null() {
			// shortcut: only local (`file:`) entries are listed; remote ones need remote support.
			if item["uri"]["scheme"] == "file" {
				let prefix = if id == "openRecentFile" { FILE_PREFIX } else { OPEN_PREFIX };
				let menu_id = format!("{prefix}{}", item["uri"]["path"].as_str().unwrap_or_default());
				submenu.append(&MenuItemBuilder::with_id(menu_id, &label).build(app)?)?;
			}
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
				let checked = item["checked"].as_bool();
				// A key tauri cannot parse fails the build: retry without the shortcut.
				let build = |accelerator: &Option<String>| -> tauri::Result<()> {
					let menu_id = menu_id(id, accelerator.as_ref().and(key["userSettingsLabel"].as_str()));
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
			// tauri key names have no underscore (`numpad_add` -> `Numpadadd`).
			k => {
				let k = k.replace('_', "");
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
				self.0.update(arg.into_json()[1].take());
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
	fn click_ids() {
		assert_eq!(click_event("cmd:a.b").unwrap()["args"][0]["id"], "a.b");
		assert_eq!(click_event("kb:shift+cmd+p").unwrap()["channel"], "vscode:runKeybinding");
		assert!(click_event("other").is_none());
	}

	#[test]
	fn window_opening_items_keep_their_command() {
		assert_eq!(menu_id("workbench.action.newWindow", Some("shift+cmd+n")), "cmd:workbench.action.newWindow");
		assert_eq!(menu_id("a.b", Some("cmd+b")), "kb:cmd+b");
		assert_eq!(menu_id("a.b", None), "cmd:a.b");
	}

	#[test]
	fn accelerators() {
		assert_eq!(accelerator("shift+cmd+p").as_deref(), Some("Shift+Cmd+P"));
		assert_eq!(accelerator("cmd+k cmd+s"), None);
		assert_eq!(accelerator("alt+cmd+uparrow").as_deref(), Some("Alt+Cmd+Up"));
		// tauri parses these case-insensitively by name, or as one punctuation character.
		for (label, want) in [
			("backspace", "Backspace"),
			("enter", "Enter"),
			("tab", "Tab"),
			("space", "Space"),
			("delete", "Delete"),
			("home", "Home"),
			("end", "End"),
			("pageup", "Pageup"),
			("pagedown", "Pagedown"),
			("f1", "F1"),
			("f12", "F12"),
			(",", ","),
			(".", "."),
			("/", "/"),
			("[", "["),
			("]", "]"),
			("escape", "Esc"),
			("numpad_add", "Numpadadd"),
		] {
			assert_eq!(accelerator(&format!("cmd+{label}")).as_deref(), Some(format!("Cmd+{want}").as_str()), "{label}");
		}
	}
}
