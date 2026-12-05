//! Finder / Dock "open" events (upstream `app.on('open-file')` in `app.ts`).
//! shortcut: macOS only, the event is `RunEvent::Opened`.

use std::path::{Path, PathBuf};

use serde_json::json;
use tauri::{AppHandle, Manager, Url};

use crate::ipc::Windows;
use crate::window_config::Main;

#[derive(Debug, PartialEq)]
enum Kind {
	/// A folder or `.code-workspace` file: replaces the window's workspace.
	Workspace,
	File,
}

fn classify(path: &Path) -> Kind {
	if path.is_dir() || path.extension().is_some_and(|e| e == "code-workspace") { Kind::Workspace } else { Kind::File }
}

/// `file:` URLs only; `tenacity://` goes to `services/url.rs`.
fn file_paths(urls: &[Url]) -> Vec<PathBuf> {
	urls.iter().filter(|u| u.scheme() == "file").filter_map(|u| u.to_file_path().ok()).collect()
}

/// shortcut: one window, so a dropped folder replaces the current one (upstream opens a new window, `preferNewWindow`)
/// and files open in this window; only the first folder opens. Files dropped on a cold start, before the
/// workbench connected, are lost (folders are not: they become the startup folder).
pub fn open_urls(app: &AppHandle, urls: &[Url]) {
	let product_scheme = app.state::<Main>().product["urlProtocol"].as_str().unwrap_or("tenacity").to_owned();
	crate::services::url::handle(app, urls.iter().filter(|u| u.scheme() == product_scheme).cloned());
	let (mut folders, files): (Vec<_>, Vec<_>) = file_paths(urls).into_iter().partition(|p| classify(p) == Kind::Workspace);
	if !folders.is_empty() {
		let folder = folders.swap_remove(0);
		if app.state::<Windows>().connected() {
			// open_workspace can show a dialog: never on the main thread.
			let app = app.clone();
			std::thread::spawn(move || {
				if let Err(e) = app.state::<std::sync::Arc<crate::services::native_host::NativeHost>>().open_workspace(folder) {
					eprintln!("Tenacity: cannot open dropped folder: {e:?}");
				}
			});
		} else {
			*app.state::<Main>().folder.lock().unwrap() = Some(folder);
		}
	}
	if !files.is_empty() {
		let files: Vec<_> = files.iter().map(|p| json!({ "fileUri": crate::window_config::file_uri(p) })).collect();
		app.state::<Windows>().send_focused(&json!({ "channel": "vscode:openFiles", "args": [{ "filesToOpenOrCreate": files }] }));
	}
}

#[cfg(test)]
mod tests {
	use super::*;

	#[test]
	fn classifies_folders_workspaces_and_files() {
		let dir = std::env::temp_dir().join(format!("tenacity-open-{}", std::process::id()));
		std::fs::create_dir_all(&dir).unwrap();
		assert_eq!(classify(&dir), Kind::Workspace);
		assert_eq!(classify(Path::new("/nope/a.code-workspace")), Kind::Workspace);
		assert_eq!(classify(Path::new("/nope/a.rs")), Kind::File);
		std::fs::remove_dir_all(dir).unwrap();
	}

	#[test]
	fn keeps_only_file_urls() {
		let urls = [Url::parse("file:///tmp/a%20b.rs").unwrap(), Url::parse("tenacity://open?x=1").unwrap()];
		assert_eq!(file_paths(&urls), vec![PathBuf::from("/tmp/a b.rs")]);
	}
}
