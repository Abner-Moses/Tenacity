//! The pty host: upstream's `ptyHostMain` run under plain Node as a child process
//! (`nodePtyHostStarter.ts`, `ChildProcessServer` over `process.send`). Rust owns the child and
//! speaks Node's IPC to it: newline-delimited JSON on fd 3 (`NODE_CHANNEL_FD=3`,
//! `NODE_CHANNEL_SERIALIZATION_MODE=json`), which is what `child_process.fork` sets up.
//! The `localPty` channel bridge is slice 4.4b.

#![allow(dead_code)] // nothing calls it until 4.4b registers the channel; remove then

use std::io::{BufRead, BufReader, Read, Write};
use std::os::fd::AsRawFd;
use std::os::unix::net::UnixStream;
use std::os::unix::process::CommandExt;
use std::path::Path;
use std::process::{Child, Command, Stdio};
use std::sync::Mutex;
use std::sync::mpsc::{self, Receiver};

use serde_json::Value;

/// shortcut: dev Node path; packaging bundles Node 24 (ROADMAP 8.1). `TENACITY_NODE` overrides.
const NODE: &str = "/opt/homebrew/opt/node@24/bin/node";

pub struct PtyHost {
	child: Child,
	writer: Mutex<UnixStream>,
	/// Messages the child sent with `process.send`. Take it once with `receiver.take()`.
	pub receiver: Option<Receiver<Value>>,
}

impl PtyHost {
	/// Send one message (the child's `process.on('message')` receives it).
	pub fn send(&self, message: &Value) -> std::io::Result<()> {
		let mut line = serde_json::to_vec(message)?;
		line.push(b'\n');
		self.writer.lock().unwrap().write_all(&line)
	}
}

impl Drop for PtyHost {
	fn drop(&mut self) {
		let _ = self.child.kill();
		let _ = self.child.wait();
	}
}

/// Run `out/bootstrap-fork.js --type=ptyHost` under Node, as `nodePtyHostStarter.ts` does.
pub fn spawn(app_root: &Path) -> std::io::Result<PtyHost> {
	// shortcut: logs go to a temp folder until the window's logsHome is plumbed through (4.4b).
	let logs = std::env::temp_dir().join("tenacity-ptyhost-logs");
	let script = app_root.join("out/bootstrap-fork.js");
	let args = [
		script.to_string_lossy().into_owned(),
		"--type=ptyHost".into(),
		"--logsPath".into(),
		logs.to_string_lossy().into_owned(),
	];
	// shortcut: upstream defaults (3 h grace, 5 min short grace, 100 lines); upstream passes the
	// per-setting values, which the Rust side does not read yet.
	let env = [
		("VSCODE_ESM_ENTRYPOINT", "vs/platform/terminal/node/ptyHostMain"),
		("VSCODE_PIPE_LOGGING", "true"),
		("VSCODE_VERBOSE_LOGGING", "true"),
		("VSCODE_RECONNECT_GRACE_TIME", "10800000"),
		("VSCODE_RECONNECT_SHORT_GRACE_TIME", "300000"),
		("VSCODE_RECONNECT_SCROLLBACK", "100"),
	];
	spawn_node(&args, &env)
}

fn forward(name: &'static str, pipe: impl Read + Send + 'static) {
	std::thread::spawn(move || {
		for line in BufReader::new(pipe).lines().map_while(Result::ok) {
			eprintln!("[ptyHost] {name}: {line}");
		}
	});
}

fn spawn_node(args: &[String], env: &[(&str, &str)]) -> std::io::Result<PtyHost> {
	let node = std::env::var("TENACITY_NODE").unwrap_or_else(|_| NODE.into());
	let (parent, child_end) = UnixStream::pair()?;
	let child_fd = child_end.as_raw_fd();
	let mut cmd = Command::new(node);
	cmd.args(args)
		.envs(env.iter().copied())
		.env("VSCODE_PARENT_PID", std::process::id().to_string())
		.env("NODE_CHANNEL_FD", "3")
		.env("NODE_CHANNEL_SERIALIZATION_MODE", "json")
		.stdin(Stdio::null())
		.stdout(Stdio::piped())
		.stderr(Stdio::piped());
	// SAFETY: only async-signal-safe calls (dup2, fcntl) between fork and exec.
	unsafe {
		cmd.pre_exec(move || {
			let rc = if child_fd == 3 {
				// already fd 3 but close-on-exec: clear the flag
				libc::fcntl(3, libc::F_SETFD, 0)
			} else {
				libc::dup2(child_fd, 3)
			};
			if rc < 0 { Err(std::io::Error::last_os_error()) } else { Ok(()) }
		});
	}
	let mut child = cmd.spawn()?;
	drop(child_end);

	if let Some(p) = child.stdout.take() {
		forward("stdout", p);
	}
	if let Some(p) = child.stderr.take() {
		forward("stderr", p);
	}

	let (tx, rx) = mpsc::channel();
	let reader = parent.try_clone()?;
	std::thread::spawn(move || {
		for line in BufReader::new(reader).lines().map_while(Result::ok) {
			match serde_json::from_str(&line) {
				Ok(v) => {
					if tx.send(v).is_err() {
						break;
					}
				}
				Err(e) => eprintln!("[ptyHost] bad IPC line: {e}"),
			}
		}
	});

	Ok(PtyHost { child, writer: Mutex::new(parent), receiver: Some(rx) })
}

#[cfg(test)]
mod tests {
	use super::*;
	use std::time::Duration;

	#[test]
	fn message_round_trips_over_node_ipc() {
		let script = "process.on('message', m => process.send({echo: m}))";
		let mut host = spawn_node(&["-e".into(), script.into()], &[]).expect("spawn node");
		host.send(&serde_json::json!({"a": [1, "two"]})).unwrap();
		let got = host.receiver.take().unwrap().recv_timeout(Duration::from_secs(10)).unwrap();
		assert_eq!(got, serde_json::json!({"echo": {"a": [1, "two"]}}));
	}
}
