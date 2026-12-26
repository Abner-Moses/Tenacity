//! Where Node lives, which environment variables must never reach a child Node process, and how the app-wide hosts
//! (pty host, shared process) are started. Extension hosts differ: a clean environment, output to the workbench.

use std::io::{BufRead, BufReader, Read};
use std::path::PathBuf;
use std::process::{Child, Command, ExitStatus, Stdio};
use std::sync::{Arc, Mutex};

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

/// A running child that any thread may signal: never a recycled pid (W60).
#[derive(Clone)]
pub struct Process {
	pid: u32,
	/// Set by `wait` once the child has exited, before it is reaped.
	exited: Arc<Mutex<bool>>,
}

impl Process {
	pub fn new(child: &Child) -> Self {
		Self { pid: child.id(), exited: Arc::default() }
	}

	pub fn has_exited(&self) -> bool {
		*self.exited.lock().unwrap()
	}

	/// Sends `signal`, unless the child is already flagged as exited.
	pub fn signal(&self, signal: i32) {
		// Held across `kill`, so `wait` can't reap the child in between.
		let exited = self.exited.lock().unwrap();
		if !*exited {
			// SAFETY: the child is not yet reaped (the flag is set before reaping), so the pid is still ours.
			unsafe { libc::kill(self.pid as i32, signal) };
		}
	}

	/// Blocks until `child` (the one this was made from) exits. Waits without reaping, then flags, then reaps.
	pub fn wait(&self, mut child: Child) -> std::io::Result<ExitStatus> {
		// SAFETY: `info` is plain output memory; WNOWAIT leaves the zombie in place.
		unsafe {
			let mut info: libc::siginfo_t = std::mem::zeroed();
			while libc::waitid(libc::P_PID, self.pid as libc::id_t, &mut info, libc::WEXITED | libc::WNOWAIT) != 0
				&& std::io::Error::last_os_error().kind() == std::io::ErrorKind::Interrupted
			{}
		}
		*self.exited.lock().unwrap() = true;
		child.wait()
	}
}

#[cfg(test)]
mod tests {
	use super::*;
	use std::os::unix::process::ExitStatusExt;

	/// Once the exit is flagged the pid may be recycled: `signal` must not touch it.
	#[test]
	fn no_signal_after_exit_is_flagged() {
		let mut sleeper = Command::new("sleep").arg("30").spawn().unwrap();
		let process = Process::new(&sleeper);
		*process.exited.lock().unwrap() = true;
		process.signal(libc::SIGTERM);
		assert!(sleeper.try_wait().unwrap().is_none());
		*process.exited.lock().unwrap() = false;
		process.signal(libc::SIGTERM);
		assert_eq!(process.wait(sleeper).unwrap().signal(), Some(libc::SIGTERM));
		assert!(process.has_exited());
	}
}
