//! `vscode:fetchShellEnv`: macOS GUI apps don't inherit the login shell's environment, so ask the
//! user's shell for it. Port of `platform/shell/node/shellEnv.ts` (10 s timeout, result cached,
//! skipped on Windows and when launched from a terminal, which already has that environment).

use std::collections::HashMap;
use std::process::{Command, Stdio};
use std::sync::OnceLock;
use std::time::Duration;

const MARK: &str = "__TENACITY_SHELL_ENV__";

pub fn get() -> HashMap<String, String> {
	static CACHE: OnceLock<HashMap<String, String>> = OnceLock::new();
	CACHE.get_or_init(resolve).clone()
}

fn resolve() -> HashMap<String, String> {
	if cfg!(windows) || std::env::var_os("VSCODE_CLI").is_some() {
		return HashMap::new();
	}
	let shell = std::env::var("SHELL").unwrap_or_else(|_| "/bin/sh".into());
	let flag = if shell.ends_with("csh") { "-ic" } else { "-ilc" };
	let child = Command::new(&shell)
		.args([flag, &format!("printf {MARK}; /usr/bin/env -0; printf {MARK}")])
		.env("VSCODE_RESOLVING_ENVIRONMENT", "1")
		.stdin(Stdio::null())
		.stdout(Stdio::piped())
		.stderr(Stdio::null())
		.spawn();
	let Ok(child) = child else {
		eprintln!("shell env: could not start {shell}");
		return HashMap::new();
	};
	let pid = child.id();
	let (tx, rx) = std::sync::mpsc::channel();
	std::thread::spawn(move || {
		let _ = tx.send(child.wait_with_output());
	});
	match rx.recv_timeout(Duration::from_secs(10)) {
		Ok(Ok(out)) => parse(&String::from_utf8_lossy(&out.stdout)),
		Ok(Err(e)) => {
			eprintln!("shell env: {e}");
			HashMap::new()
		}
		Err(_) => {
			eprintln!("shell env: {shell} took longer than 10 s, using the app's environment");
			// SAFETY: plain syscall on the shell's pid; it is still our unreaped child, so the pid is not reused.
			unsafe { libc::kill(pid as libc::pid_t, libc::SIGTERM) };
			HashMap::new()
		}
	}
}

/// The NUL-separated `env -0` output between the two marks (shell startup files may print noise).
fn parse(stdout: &str) -> HashMap<String, String> {
	let Some(body) = stdout.split(MARK).nth(1) else {
		return HashMap::new();
	};
	let mut env: HashMap<String, String> = body
		.split('\0')
		.filter_map(|line| line.split_once('='))
		.map(|(k, v)| (k.to_owned(), v.to_owned()))
		.collect();
	env.remove("VSCODE_RESOLVING_ENVIRONMENT");
	env.remove("XDG_RUNTIME_DIR");
	env
}

#[cfg(test)]
mod tests {
	use super::*;

	#[test]
	fn parses_between_marks_and_drops_internal_vars() {
		let out = format!("motd noise\n{MARK}PATH=/a:/b\0MULTI=x\ny=z\0VSCODE_RESOLVING_ENVIRONMENT=1\0{MARK}");
		let env = parse(&out);
		assert_eq!(env.get("PATH").map(String::as_str), Some("/a:/b"));
		assert_eq!(env.get("MULTI").map(String::as_str), Some("x\ny=z"));
		assert!(!env.contains_key("VSCODE_RESOLVING_ENVIRONMENT"));
		assert!(parse("no marks").is_empty());
	}
}
