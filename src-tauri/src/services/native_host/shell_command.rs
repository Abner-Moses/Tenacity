//! "Install 'tenacity' command in PATH": a symlink in `/usr/local/bin`.
// shortcut: macOS only.

use std::path::{Path, PathBuf};

use serde_json::json;
use tauri::{AppHandle, Manager, WebviewWindow};
use vscode_ipc::CallError;

use super::super::failed;
use super::dialogs::show_message_box;

/// Link target: the packaged `<appRoot>/bin/tenacity`, else the repo copy (dev).
fn shell_command_target(app_root: &Path) -> Option<PathBuf> {
	["bin/tenacity", "resources/darwin/bin/tenacity"].iter().map(|p| app_root.join(p)).find(|p| p.is_file())
}

/// Runs `shell_script` through `osascript` with the macOS administrator prompt.
fn run_as_admin(shell_script: &str) -> bool {
	let apple = format!("do shell script \"{shell_script}\" with administrator privileges");
	std::process::Command::new("osascript").arg("-e").arg(apple).status().is_ok_and(|s| s.success())
}

// shortcut: paths with quotes or backslashes are refused for the admin prompt instead of escaped.
fn safe_for_script(path: &Path) -> bool {
	!path.to_string_lossy().contains(['\'', '"', '\\'])
}

/// `(source, target)` of the link, like upstream's `getShellCommandLink`.
fn shell_command_link(app: &AppHandle) -> Result<(PathBuf, PathBuf), CallError> {
	let main = app.state::<crate::window_config::Main>();
	let name = main.product["applicationName"].as_str().unwrap_or("tenacity");
	let target = shell_command_target(&main.app_root).ok_or_else(|| CallError::message(format!("Unable to find shell script in '{}'", main.app_root.display())))?;
	Ok((Path::new("/usr/local/bin").join(name), target))
}

/// Asks before the admin prompt; Cancel throws upstream's `CancellationError`.
fn confirm_escalation(app: &AppHandle, parent: &WebviewWindow, what: &str) -> Result<(), CallError> {
	let name = app.state::<crate::window_config::Main>().product["nameShort"].as_str().unwrap_or("Tenacity").to_owned();
	let options = json!({ "type": "info", "message": format!("{name} will now prompt with 'osascript' for Administrator privileges to {what} the shell command."), "buttons": ["OK", "Cancel"] });
	if show_message_box(app, parent, &options)?["response"] == 1 { Err(CallError::new("Canceled", "Canceled")) } else { Ok(()) }
}

pub fn install(app: &AppHandle, parent: &WebviewWindow) -> Result<(), CallError> {
	let (source, target) = shell_command_link(app)?;
	if std::fs::canonicalize(&source).is_ok_and(|real| Some(real) == std::fs::canonicalize(&target).ok()) {
		return Ok(());
	}
	// Plain symlink first; only a permission error needs the admin prompt (owner, 2026-12-05).
	let plain = std::fs::create_dir_all("/usr/local/bin").and_then(|()| {
		if source.symlink_metadata().is_ok() {
			std::fs::remove_file(&source)?;
		}
		std::os::unix::fs::symlink(&target, &source)
	});
	match plain {
		Ok(()) => Ok(()),
		Err(e) if e.kind() == std::io::ErrorKind::PermissionDenied => {
			let fail = || CallError::message(format!("Unable to install the shell command '{}'.", source.display()));
			if !safe_for_script(&source) || !safe_for_script(&target) {
				return Err(fail());
			}
			confirm_escalation(app, parent, "install")?;
			let script = format!("mkdir -p /usr/local/bin && ln -sf '{}' '{}'", target.display(), source.display());
			if run_as_admin(&script) { Ok(()) } else { Err(fail()) }
		}
		Err(e) => Err(failed(e)),
	}
}

pub fn uninstall(app: &AppHandle, parent: &WebviewWindow) -> Result<(), CallError> {
	let (source, _) = shell_command_link(app)?;
	match std::fs::remove_file(&source) {
		Err(e) if e.kind() == std::io::ErrorKind::PermissionDenied => {
			let fail = || CallError::message(format!("Unable to uninstall the shell command '{}'.", source.display()));
			if !safe_for_script(&source) {
				return Err(fail());
			}
			confirm_escalation(app, parent, "uninstall")?;
			if run_as_admin(&format!("rm '{}'", source.display())) { Ok(()) } else { Err(fail()) }
		}
		Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(()),
		Err(e) => Err(failed(e)),
		Ok(()) => Ok(()),
	}
}

#[cfg(test)]
mod tests {
	use super::*;

	#[test]
	fn safe_for_script_refuses_quotes_and_backslashes() {
		assert!(safe_for_script(Path::new("/usr/local/bin/tenacity")));
		for bad in ["/a'b", "/a\"b", "/a\\b"] {
			assert!(!safe_for_script(Path::new(bad)), "{bad}");
		}
	}
	#[test]
	fn shell_command_target_prefers_the_bundle_script() {
		let root = std::env::temp_dir().join(format!("tenacity-shellcmd-{}", std::process::id()));
		let dev = root.join("resources/darwin/bin");
		std::fs::create_dir_all(&dev).unwrap();
		assert_eq!(shell_command_target(&root), None);
		std::fs::write(dev.join("tenacity"), "").unwrap();
		assert_eq!(shell_command_target(&root), Some(dev.join("tenacity")));
		std::fs::create_dir_all(root.join("bin")).unwrap();
		std::fs::write(root.join("bin/tenacity"), "").unwrap();
		assert_eq!(shell_command_target(&root), Some(root.join("bin/tenacity")));
		std::fs::remove_dir_all(&root).unwrap();
	}
}
