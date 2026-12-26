//! Main-process services the workbench reaches over `ChannelServer` (docs/ARCHITECTURE.md,
//! "Main-process services: upstream → Rust"). Each keeps upstream's channel, command and event
//! names, argument and return shapes, and error names.

pub mod encryption;
pub mod extension_host_debug;
pub mod extension_host_starter;
pub mod external_terminal;
pub mod files;
pub mod keyboard_layout;
pub mod lifecycle;
pub mod logger;
pub mod menubar;
pub mod message_port;
pub mod native_host;
pub mod node;
pub mod open_files;
pub mod profiles;
pub mod pty_host;
pub mod shared_process;
pub mod storage;
pub mod update;
pub mod url;
pub mod webview;
pub mod workspaces;

use std::path::PathBuf;

use vscode_ipc::CallError;

/// Any error as a plain `Error` for the workbench.
fn failed(e: impl std::fmt::Display) -> CallError {
	CallError::message(e.to_string())
}

/// Runs blocking work off the main thread, which `vscode_message` runs on.
async fn blocking<T: Send + 'static>(work: impl FnOnce() -> Result<T, CallError> + Send + 'static) -> Result<T, CallError> {
	tauri::async_runtime::spawn_blocking(work).await.map_err(failed)?
}

/// The file system path of a `file:` `UriComponents`. The local window's URI transformer is the
/// identity (upstream `DefaultURITransformer`), so `path` is the path.
/// shortcut: Unix paths only; Windows needs `/c:/x` → `c:\x` when Windows support lands.
pub fn file_path(uri: &serde_json::Value) -> Result<PathBuf, CallError> {
	match (uri["scheme"].as_str(), uri["path"].as_str()) {
		(Some("file"), Some(path)) => Ok(PathBuf::from(path)),
		_ => Err(CallError::message(format!("Expected a file URI, got {uri}"))),
	}
}

/// Upstream's macOS `mnemonicMenuLabel` and `mnemonicButtonLabel`: drops `&&` and `(&&X)`.
fn strip_mnemonics(label: &str) -> String {
	let mut out = String::new();
	let mut rest = label;
	while !rest.is_empty() {
		let bytes = rest.as_bytes();
		if bytes.starts_with(b"(&&") && bytes.len() >= 5 && bytes[4] == b')' && (bytes[3].is_ascii_alphanumeric() || bytes[3] == b'_') {
			rest = &rest[5..];
		} else if bytes.starts_with(b"&&") {
			rest = &rest[2..];
		} else {
			let c = rest.chars().next().unwrap();
			out.push(c);
			rest = &rest[c.len_utf8()..];
		}
	}
	out
}

#[cfg(test)]
mod tests {
	use super::*;

	#[test]
	fn mnemonics_are_stripped() {
		assert_eq!(strip_mnemonics("Do&&n't Save"), "Don't Save");
		assert_eq!(strip_mnemonics("保存(&&S)"), "保存");
		assert_eq!(strip_mnemonics("&&Yes"), "Yes");
		assert_eq!(strip_mnemonics("a & b"), "a & b");
	}
}
