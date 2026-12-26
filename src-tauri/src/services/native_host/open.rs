//! Opening folders, workspaces and files in windows (upstream `windowsMainService.open`).

use std::path::PathBuf;

use serde_json::{Value as Json, json};
use tauri::{AppHandle, Manager, WebviewWindow};
use vscode_ipc::CallError;

use super::super::{failed, file_path, lifecycle};
use super::dialogs;

/// `pick*AndOpen`: pick, then open what was picked in this window like `doOpenPicked`.
pub fn pick_and_open(app: &AppHandle, window: &WebviewWindow, options: &Json, folders: bool, multiple: bool, extension: Option<&str>) -> Result<Json, CallError> {
	let mut options = options.clone();
	if options["title"].as_str().is_none() {
		options["title"] = json!(match (folders, extension, multiple) {
			(_, Some(_), _) => "Open Workspace from File",
			(true, ..) => "Open Folder",
			(_, _, true) => "Open",
			_ => "Open File",
		});
	}
	if let Some(ext) = extension {
		options["filters"] = json!([{ "name": "Workspace", "extensions": [ext] }]);
	}
	let paths = dialogs::pick(app, window, &options, folders, multiple);
	if paths.is_empty() {
		return Ok(Json::Null);
	}
	// Like upstream's `doOpenPicked`: a folder or workspace replaces this window's unless `forceNewWindow`.
	if folders || extension.is_some() {
		let folder = paths.into_iter().next().unwrap();
		let reuse = options["forceNewWindow"].as_bool() != Some(true);
		open_in(app, window.label(), folder, reuse).map_err(failed)?;
	} else {
		app.state::<crate::windows::Windows>().send_to(window.label(), &open_files_event(&paths));
	}
	Ok(Json::Null)
}

/// Replace the window's folder / workspace (`None`: empty window) and reload it, unless the workbench vetoes.
fn open_workspace(app: &AppHandle, label: &str, folder: Option<PathBuf>) {
	let label = label.to_owned();
	lifecycle::start(app, lifecycle::Reason::Load, Some(label.clone()), move |app| {
		app.state::<crate::windows::Windows>().set_folder(&label, folder);
		lifecycle::reload_window(app, &label);
	});
}

/// Upstream `windowsMainService.open`: a window that already has `folder` is focused (even the calling one);
/// else `reuse` loads it into window `label`, or a new window opens.
pub(crate) fn open_in(app: &AppHandle, label: &str, folder: PathBuf, reuse: bool) -> tauri::Result<Open> {
	let open = decide(app.state::<crate::windows::Windows>().with_folder(&folder), reuse);
	match &open {
		Open::Focus(existing) => crate::windows::focus(app, existing)?,
		Open::Reuse => open_workspace(app, label, Some(folder)),
		Open::New => drop(crate::windows::open_window(app, Some(folder))?),
	}
	Ok(open)
}

/// `openWindow`: upstream `windowsMainService.open` for the API context.
pub fn open_window(app: &AppHandle, window: &WebviewWindow, args: &[Json]) -> Result<(), CallError> {
	// Upstream opens nothing for an empty `toOpen` list.
	let Some(request) = open_request(args) else { return Ok(()) };
	if request.workspaces.is_empty() && request.files.is_empty() {
		if request.new_window {
			crate::windows::open_window(app, None).map_err(failed)?;
		} else {
			open_workspace(app, window.label(), None);
		}
	}
	// Folders already open are focused; the first other one may reuse this window, the rest open new ones.
	let mut reuse = !request.new_window;
	for folder in request.workspaces {
		if !matches!(open_in(app, window.label(), folder, reuse).map_err(failed)?, Open::Focus(_)) {
			reuse = false;
		}
	}
	// shortcut: files always open in the calling window (upstream may open them in a new window or the folder's window).
	if !request.files.is_empty() {
		app.state::<crate::windows::Windows>().send_to(window.label(), &open_files_event(&request.files));
	}
	Ok(())
}

/// The `vscode:openFiles` event for these files.
pub(crate) fn open_files_event(paths: &[PathBuf]) -> Json {
	ipaths_event(paths.iter().map(|p| crate::window_config::path_to_open(p, None)).collect())
}

/// The same event for ready-made `IPath`s (with selections).
pub(crate) fn ipaths_event(files: Vec<Json>) -> Json {
	json!({ "channel": "vscode:openFiles", "args": [{ "filesToOpenOrCreate": files }] })
}

/// What `openWindow` asked for: `openWindow(options)` (an empty window) or `openWindow(toOpen[], options)`.
#[derive(Debug, PartialEq)]
struct OpenRequest {
	/// Folders and `.code-workspace` files, each for its own window.
	workspaces: Vec<PathBuf>,
	files: Vec<PathBuf>,
	/// Open in a new window instead of the calling one.
	new_window: bool,
}

/// What `open_in` did with a folder.
#[derive(Debug, PartialEq)]
pub enum Open {
	/// The folder is already open in this window: focus it.
	Focus(String),
	/// Load it into the calling window.
	Reuse,
	New,
}

fn decide(existing: Option<String>, reuse: bool) -> Open {
	match existing {
		Some(label) => Open::Focus(label),
		None if reuse => Open::Reuse,
		None => Open::New,
	}
}

/// Parses `[windowId, options]` or `[windowId, toOpen[], options]`. Non-`file:` URIs are skipped.
/// `None`: an empty `toOpen` list, which opens nothing.
fn open_request(args: &[Json]) -> Option<OpenRequest> {
	let (to_open, options) = match args.get(1) {
		Some(Json::Array(items)) if items.is_empty() => return None,
		Some(Json::Array(items)) => (items.as_slice(), args.get(2)),
		options => (&[][..], options),
	};
	let flag = |name: &str| options.and_then(|o| o[name].as_bool()).unwrap_or(false);
	let path = |item: &Json, key: &str| file_path(&item[key]).ok();
	let workspaces: Vec<PathBuf> = to_open.iter().filter_map(|i| path(i, "folderUri").or_else(|| path(i, "workspaceUri"))).collect();
	let files: Vec<PathBuf> = to_open.iter().filter_map(|i| path(i, "fileUri")).collect();
	// Upstream: an empty window is new unless `forceReuseWindow`; folders reuse the window unless `forceNewWindow` / `preferNewWindow`.
	// shortcut: window.openFoldersInNewWindow setting is ignored, read it if users ask
	let new_window = !flag("forceReuseWindow") && (to_open.is_empty() || flag("forceNewWindow") || flag("preferNewWindow"));
	// Upstream opens nothing when no entry is a URI it can open (e.g. only virtual-FS folders).
	if !to_open.is_empty() && workspaces.is_empty() && files.is_empty() {
		return None;
	}
	Some(OpenRequest { workspaces, files, new_window })
}

#[cfg(test)]
mod tests {
	use super::*;

	#[test]
	fn open_request_parses_both_overloads() {
		let uri = |p: &str| json!({ "scheme": "file", "path": p });
		assert_eq!(open_request(&[json!(1), json!([]), json!({ "forceNewWindow": true })]), None, "empty list opens nothing");
		let empty = open_request(&[json!(1), json!({})]).unwrap();
		assert_eq!(empty, OpenRequest { workspaces: vec![], files: vec![], new_window: true });
		assert!(open_request(&[json!(1)]).unwrap().new_window, "no options: a new empty window");
		assert!(!open_request(&[json!(1), json!({ "forceReuseWindow": true })]).unwrap().new_window, "Close Folder empties this window");
		let to_open = json!([{ "folderUri": uri("/a") }, { "workspaceUri": uri("/w.code-workspace") }, { "fileUri": uri("/f.rs") }, { "folderUri": { "scheme": "vscode-remote", "path": "/r" } }]);
		let reuse = open_request(&[json!(1), to_open.clone(), json!({})]).unwrap();
		assert_eq!(reuse, OpenRequest { workspaces: vec!["/a".into(), "/w.code-workspace".into()], files: vec!["/f.rs".into()], new_window: false });
		assert!(open_request(&[json!(1), to_open.clone(), json!({ "forceNewWindow": true })]).unwrap().new_window);
		assert!(open_request(&[json!(1), to_open.clone(), json!({ "preferNewWindow": true })]).unwrap().new_window);
		assert!(!open_request(&[json!(1), to_open, json!({ "forceNewWindow": true, "forceReuseWindow": true })]).unwrap().new_window);
		assert_eq!(open_request(&[json!(1), json!([{ "folderUri": { "scheme": "vscode-remote", "path": "/r" } }]), json!({})]), None, "only unopenable URIs: nothing");
	}
	#[test]
	fn open_in_focuses_an_open_folder_first() {
		assert_eq!(decide(Some("window-2".into()), true), Open::Focus("window-2".into()));
		assert_eq!(decide(Some("window-2".into()), false), Open::Focus("window-2".into()));
		assert_eq!(decide(None, true), Open::Reuse);
		assert_eq!(decide(None, false), Open::New);
	}
}
