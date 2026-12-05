//! Where Node lives and which environment variables must never reach a child Node process.

use std::path::PathBuf;

/// Variables that make Node load foreign code or change its behaviour (upstream strips the same).
pub const DANGEROUS_ENV: [&str; 5] = ["DEBUG", "NODE_OPTIONS", "VSCODE_NODE_OPTIONS", "LD_PRELOAD", "DYLD_INSERT_LIBRARIES"];

/// shortcut: dev Node path; packaging bundles Node 24 (ROADMAP 8.1). `TENACITY_NODE` overrides it.
pub fn node_path() -> PathBuf {
	if let Some(p) = std::env::var_os("TENACITY_NODE") {
		return p.into();
	}
	let brew = PathBuf::from("/opt/homebrew/opt/node@24/bin/node");
	if brew.exists() { brew } else { "node".into() }
}
