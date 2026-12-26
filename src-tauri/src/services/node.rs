//! Where Node lives, which environment variables must never reach a child Node process, and how the app-wide hosts
//! (pty host, shared process) are started. Extension hosts differ: a clean environment, output to the workbench.

use std::io::{BufRead, BufReader, Read};
use std::path::PathBuf;
use std::process::{Child, Command, Stdio};

/// Variables that make Node load foreign code or change its behaviour (upstream strips the same).
pub const DANGEROUS_ENV: [&str; 5] = ["DEBUG", "NODE_OPTIONS", "VSCODE_NODE_OPTIONS", "LD_PRELOAD", "DYLD_INSERT_LIBRARIES"];

/// `<App>.app/Contents/Resources` when running from a bundle (it holds `app/`, `node/`, `tools/`, see scripts/stage-resources.mjs).
// shortcut: macOS only, the bundle layout is `Contents/MacOS/<exe>` next to `Contents/Resources`.
pub fn bundle_resources() -> Option<PathBuf> {
	let dir = std::env::current_exe().ok()?.parent()?.parent()?.join("Resources");
	dir.join("app").is_dir().then_some(dir)
}

/// Debug builds: `TENACITY_NODE` wins. Then the bundled Node 24 in a bundle, else the Homebrew dev Node.
pub fn node_path() -> PathBuf {
	if cfg!(debug_assertions) && let Some(p) = std::env::var_os("TENACITY_NODE") {
		return p.into();
	}
	if let Some(node) = bundle_resources().map(|r| r.join("node/bin/node")).filter(|n| n.is_file()) {
		return node;
	}
	let brew = PathBuf::from("/opt/homebrew/opt/node@24/bin/node");
	if brew.exists() { brew } else { "node".into() }
}

/// Starts `cmd` (a `node_path()` command) with our environment minus `DANGEROUS_ENV`; its output goes to stderr as `[name] …` lines.
pub fn spawn_host(cmd: &mut Command, name: &'static str) -> std::io::Result<Child> {
	cmd.env("VSCODE_PARENT_PID", std::process::id().to_string()).stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::piped());
	for k in DANGEROUS_ENV {
		cmd.env_remove(k);
	}
	let mut child = cmd.spawn()?;
	forward(name, "stdout", child.stdout.take().unwrap());
	forward(name, "stderr", child.stderr.take().unwrap());
	Ok(child)
}

fn forward(name: &'static str, stream: &'static str, pipe: impl Read + Send + 'static) {
	std::thread::spawn(move || {
		for line in BufReader::new(pipe).lines().map_while(Result::ok) {
			eprintln!("[{name}] {stream}: {line}");
		}
	});
}
