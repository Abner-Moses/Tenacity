//! Finder / Dock "open" events (upstream `app.on('open-file')` in `app.ts`).
//! shortcut: macOS only, the event is `RunEvent::Opened`.

use std::path::{Path, PathBuf};

use tauri::{AppHandle, Manager, Url};

use crate::ipc::Windows;
use crate::window_config::Main;

#[derive(Debug, PartialEq)]
enum Kind {
	/// A folder or `.code-workspace` file: opens in its own window.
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

/// Like upstream, each folder opens in a new window (or focuses the window that has it open) and files open
/// in the focused window. On a cold start the first folder goes to the startup window if it is still empty.
/// shortcut: files dropped on a cold start, before the workbench connected, are lost.
pub fn open_urls(app: &AppHandle, urls: &[Url]) {
	let product_scheme = app.state::<Main>().product["urlProtocol"].as_str().unwrap_or("tenacity").to_owned();
	crate::services::url::handle(app, urls.iter().filter(|u| u.scheme() == product_scheme).cloned());
	let (folders, files): (Vec<_>, Vec<_>) = file_paths(urls).into_iter().partition(|p| classify(p) == Kind::Workspace);
	let windows = app.state::<Windows>();
	let mut folders = folders.into_iter();
	// Cold start only: the startup window is the only one and its workbench has not connected yet.
	if windows.count() == 1 && !windows.connected() {
		if let Some(label) = windows.focused().filter(|l| windows.folder(l).is_none()) {
			windows.set_folder(&label, folders.next());
		}
	}
	for folder in folders {
		if let Err(e) = crate::open_folder(app, folder) {
			eprintln!("Tenacity: cannot open dropped folder: {e}");
		}
	}
	if !files.is_empty() {
		windows.send_focused(&crate::services::native_host::open_files_event(&files));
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
