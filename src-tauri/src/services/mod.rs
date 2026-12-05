//! Main-process services the workbench reaches over `ChannelServer` (docs/ARCHITECTURE.md,
//! "Main-process services: upstream → Rust"). Each keeps upstream's channel, command and event
//! names, argument and return shapes, and error names.

#[cfg_attr(not(test), expect(dead_code, reason = "wired into ipc.rs in ROADMAP 4.2b; delete this line then"))]
pub mod extension_host_starter;
pub mod files;
pub mod keyboard_layout;
pub mod lifecycle;
pub mod logger;
pub mod menubar;
#[cfg_attr(not(test), expect(dead_code, reason = "wired into ipc.rs in ROADMAP 4.1 slice 3; delete this line then"))]
pub mod message_port;
pub mod native_host;
pub mod node;
pub mod open_files;
pub mod profiles;
#[cfg_attr(not(test), expect(dead_code, reason = "wired into ipc.rs in ROADMAP 4.4b; delete this line then"))]
pub mod pty_host;
pub mod storage;
pub mod url;
pub mod workspaces;

use std::path::PathBuf;

use vscode_ipc::CallError;

/// The file system path of a `file:` `UriComponents`. The local window's URI transformer is the
/// identity (upstream `DefaultURITransformer`), so `path` is the path.
/// shortcut: Unix paths only; Windows needs `/c:/x` → `c:\x` when Windows support lands.
pub fn file_path(uri: &serde_json::Value) -> Result<PathBuf, CallError> {
	match (uri["scheme"].as_str(), uri["path"].as_str()) {
		(Some("file"), Some(path)) => Ok(PathBuf::from(path)),
		_ => Err(CallError::message(format!("Expected a file URI, got {uri}"))),
	}
}
