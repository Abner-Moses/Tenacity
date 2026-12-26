//! What the next start remembers: the open folders (`windows.json`) and the theme's background (`background`).

use std::path::PathBuf;

use tauri::window::Color;

use crate::window_config::Main;

impl Main {
	/// Remembers the open folders for the next start (upstream `WindowsStateHandler`).
	/// shortcut: folders only, no window size or position, and `window.restoreWindows` is ignored (always "all"); add when asked.
	pub fn save_session(&self, folders: &[PathBuf]) {
		let json = serde_json::to_vec(folders).map_err(std::io::Error::from);
		if let Err(e) = json.and_then(|json| std::fs::write(self.user_data_dir.join("windows.json"), json)) {
			eprintln!("Tenacity: cannot save the open windows: {e}");
		}
	}

	/// The folders to reopen, without those that are gone.
	pub fn saved_session(&self) -> Vec<PathBuf> {
		let json = std::fs::read(self.user_data_dir.join("windows.json")).unwrap_or_default();
		let folders: Vec<PathBuf> = serde_json::from_slice(&json).unwrap_or_default();
		folders.into_iter().filter(|f| f.exists()).collect()
	}

	/// Remembers the theme's background for the next window (upstream `themeMainService.saveWindowSplash`).
	/// shortcut: the color only, not the splash's part layout; add it when window sizes are restored (W51).
	pub fn save_background(&self, color: &str) {
		let valid = color.parse::<Color>().map_err(std::io::Error::other);
		if let Err(e) = valid.and_then(|_| std::fs::write(self.user_data_dir.join("background"), color)) {
			eprintln!("Tenacity: cannot save the window background: {e}");
		}
	}

	/// The saved background, else the default theme's (Dark 2026 `editor.background`).
	pub fn background(&self) -> Color {
		let saved = std::fs::read_to_string(self.user_data_dir.join("background")).unwrap_or_default();
		saved.parse().unwrap_or(Color(0x12, 0x13, 0x14, 0xff))
	}
}

#[cfg(test)]
mod tests {
	use serde_json::json;

	use super::*;

	#[test]
	fn session_and_background_survive_a_restart() {
		let dir = std::env::temp_dir().join(format!("tenacity-session-{}", std::process::id()));
		std::fs::create_dir_all(&dir).unwrap();
		let main = Main { app_root: PathBuf::new(), product: json!({}), user_data_dir: dir.clone(), logs_path: PathBuf::new(), machine_id: String::new(), webview: (1, String::new()) };
		assert!(main.saved_session().is_empty());
		main.save_session(&[dir.join("gone"), dir.clone()]);
		assert_eq!(main.saved_session(), std::slice::from_ref(&dir));
		std::fs::write(dir.join("windows.json"), "broken").unwrap();
		assert!(main.saved_session().is_empty());

		let default = main.background();
		main.save_background("red;}");
		assert_eq!(main.background(), default);
		main.save_background("#fafafd");
		assert_eq!(main.background(), Color(0xfa, 0xfa, 0xfd, 0xff));
		std::fs::remove_dir_all(&dir).unwrap();
	}
}
