//! Finder / Dock "open" events (upstream `app.on('open-file')` in `app.ts`).
//! shortcut: macOS only, the event is `RunEvent::Opened`.

use std::path::{Path, PathBuf};
use std::sync::Mutex;

use tauri::{AppHandle, Manager, Url};

use crate::windows::Windows;
use crate::window_config::Main;

#[derive(Debug, PartialEq)]
enum Kind {
	/// A folder or `.code-workspace` file: opens in its own window.
	Workspace,
	File,
}

fn classify(path: &Path) -> Kind {
	if path.is_dir() || crate::window_config::is_workspace_file(path) { Kind::Workspace } else { Kind::File }
}

/// Open events that arrived before `setup` ran: macOS can deliver them ahead of tao's `Ready`, when neither the
/// startup window nor the state it needs exists. `None` once `setup` has taken them.
pub struct Early(Mutex<Option<Vec<Url>>>);

impl Default for Early {
	fn default() -> Self {
		Self(Mutex::new(Some(Vec::new())))
	}
}

impl Early {
	/// Keeps the URLs when setup is still to come; `false` means: open them now.
	fn hold(&self, urls: &[Url]) -> bool {
		self.0.lock().unwrap().as_mut().map(|held| held.extend_from_slice(urls)).is_some()
	}

	fn release(&self) -> Vec<Url> {
		self.0.lock().unwrap().take().unwrap_or_default()
	}
}

/// Called at the end of `setup`: opens what arrived before it.
pub fn setup_done(app: &AppHandle) {
	let urls = app.state::<Early>().release();
	if !urls.is_empty() {
		open_urls(app, &urls);
	}
}

/// `file:` URLs only; `tenacity://` goes to `services/url.rs`. Normalized because macOS sends folders as `file:///a/`:
/// with the slash the folder gets another workspace id, so its unsaved edits, tabs and trust are not found.
fn file_paths(urls: &[Url]) -> Vec<PathBuf> {
	urls.iter().filter(|u| u.scheme() == "file").filter_map(|u| u.to_file_path().ok()).map(|p| crate::protocol::normalize(&p)).collect()
}

/// Like upstream, each folder opens in a new window (or focuses the window that has it open) and files open
/// in the focused window. On a cold start the first folder goes to the startup window if it is still empty.
pub fn open_urls(app: &AppHandle, urls: &[Url]) {
	if app.state::<Early>().hold(urls) {
		return;
	}
	let product_scheme = app.state::<Main>().product["urlProtocol"].as_str().unwrap_or("tenacity").to_owned();
	crate::services::url::handle(app, urls.iter().filter(|u| u.scheme() == product_scheme).cloned());
	let (folders, files): (Vec<_>, Vec<_>) = file_paths(urls).into_iter().partition(|p| classify(p) == Kind::Workspace);
	let windows = app.state::<Windows>();
	let mut folders = folders.into_iter();
	// Cold start only: the startup window is the only one and its workbench has not connected yet.
	if windows.count() == 1
		&& !windows.connected()
		&& let Some(label) = windows.focused().filter(|l| windows.folder(l).is_none())
	{
		windows.set_folder(&label, folders.next());
	}
	for folder in folders {
		if let Err(e) = crate::windows::open_folder(app, folder) {
			eprintln!("Tenacity: cannot open dropped folder: {e}");
		}
	}
	if !files.is_empty()
		&& let Some(label) = windows.focused()
	{
		windows.open_files(&label, files.iter().map(|p| crate::window_config::path_to_open(p, None)).collect());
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
	fn holds_urls_until_setup() {
		let early = Early::default();
		let url = [Url::parse("file:///tmp/a").unwrap()];
		assert!(early.hold(&url));
		assert_eq!(early.release(), url);
		assert!(!early.hold(&url));
		assert!(early.release().is_empty());
	}

	#[test]
	fn keeps_only_file_urls() {
		let urls = [Url::parse("file:///tmp/a%20b.rs").unwrap(), Url::parse("tenacity://open?x=1").unwrap()];
		assert_eq!(file_paths(&urls), vec![PathBuf::from("/tmp/a b.rs")]);
	}

	#[test]
	fn folder_urls_lose_their_trailing_slash() {
		let paths = file_paths(&["file:///tmp/a%20b/".parse().unwrap()]);
		// As text: `Path` equality ignores a trailing slash.
		assert_eq!(paths[0].to_str(), Some("/tmp/a b"));
	}
}
