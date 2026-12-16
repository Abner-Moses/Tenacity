//! `externalTerminal` channel. Port of the macOS part of `MacExternalTerminalService`
//! (`platform/externalTerminal/node/externalTerminalService.ts`): "Open in External Terminal"
//! and debugging's `runInTerminal` with the user's terminal app.
//! shortcut: macOS only (Terminal.app, iTerm.app, Ghostty.app); other platforms' terminals are not ported.

use std::path::{Path, PathBuf};
use std::process::Command;

use futures::future::{BoxFuture, FutureExt};
use serde_json::{Value as Json, json};
use vscode_ipc::{CallError, EventStream, ServerChannel, Value};

const DEFAULT_TERMINAL: &str = "Terminal.app";
const TITLE: &str = "VS Code Console";

pub struct Channel {
	app_root: PathBuf,
}

impl Channel {
	pub fn new(app_root: PathBuf) -> Self {
		Self { app_root }
	}

	/// The AppleScript helper: compiled output if present, else the source tree (dev).
	fn script(&self, name: &str) -> PathBuf {
		let rel = format!("vs/workbench/contrib/externalTerminal/node/{name}.scpt");
		let out = self.app_root.join("out").join(&rel);
		if out.exists() { out } else { self.app_root.join("src").join(rel) }
	}

	fn handle(&self, command: &str, args: &[Json]) -> Result<Json, CallError> {
		match command {
			"getDefaultTerminalForPlatforms" => Ok(json!({ "windows": "cmd.exe", "linux": "xterm", "osx": DEFAULT_TERMINAL })),
			"openTerminal" => {
				let app = terminal_app(arg(args, 0))?;
				let mut cmd = Command::new("/usr/bin/open");
				cmd.args(["-a", &app, "--"]);
				if let Some(cwd) = arg(args, 1).as_str() {
					cmd.arg(directory(cwd)?);
				}
				run(cmd, &app).map(|_| Json::Null)
			}
			"runInTerminal" => {
				let (title, dir, run_args, env) = (arg(args, 0), directory(str_of(arg(args, 1))?)?, string_list(arg(args, 2))?, arg(args, 3));
				let app = terminal_app(arg(args, 4))?;
				let cmd = match app.as_str() {
					DEFAULT_TERMINAL | "iTerm.app" => {
						let helper = self.script(if app == DEFAULT_TERMINAL { "TerminalHelper" } else { "iTermHelper" });
						let mut cmd = Command::new("/usr/bin/osascript");
						cmd.args(osascript_args(&helper, title.as_str().unwrap_or_default(), &dir, &run_args, env));
						cmd
					}
					"Ghostty.app" => {
						// -n: a new instance, or `open` ignores --args when Ghostty already runs.
						let mut cmd = Command::new("/usr/bin/open");
						cmd.args(["-na", "Ghostty.app", "--args"]).arg(format!("--working-directory={}", dir.display())).arg("--wait-after-command=true").arg("-e").args(&run_args);
						cmd.env_clear().envs(ghostty_env(std::env::vars(), env));
						cmd
					}
					other => return Err(CallError::message(format!("'{other}' not supported"))),
				};
				run(cmd, &app).map(|_| Json::Null)
			}
			_ => Err(CallError::not_implemented("externalTerminal", command)),
		}
	}
}

fn arg(args: &[Json], i: usize) -> &Json {
	args.get(i).unwrap_or(&Json::Null)
}

/// The `osascript` argv for the Terminal / iTerm helper script.
/// shortcut: passes only the requested variables (upstream also copies main's whole environment).
fn osascript_args(helper: &Path, title: &str, dir: &Path, args: &[String], env: &Json) -> Vec<String> {
	let mut out = vec![helper.display().to_string(), "-t".into(), if title.is_empty() { TITLE } else { title }.into(), "-w".into(), dir.display().to_string()];
	for a in args {
		out.extend(["-a".into(), a.clone()]);
	}
	for (key, value) in env.as_object().into_iter().flatten() {
		match value.as_str() {
			Some(v) => out.extend(["-e".into(), format!("{key}={v}")]),
			None => out.extend(["-u".into(), key.clone()]),
		}
	}
	out
}

/// Main's environment minus the variables upstream's `getSanitizedEnvironment` drops
/// (`ELECTRON_*`, `VSCODE_*` except a few), then the requested variables; `null` unsets.
fn ghostty_env(base: impl Iterator<Item = (String, String)>, env: &Json) -> Vec<(String, String)> {
	const KEEP: [&str; 5] = ["VSCODE_PORTABLE", "VSCODE_SHELL_LOGIN", "VSCODE_ENV_REPLACE", "VSCODE_ENV_APPEND", "VSCODE_ENV_PREPEND"];
	let mut out: Vec<_> = base
		.filter(|(k, _)| !(k.starts_with("ELECTRON_") && k.len() > 9) && !(k.starts_with("VSCODE_") && k.len() > 7 && !KEEP.contains(&k.as_str())))
		.filter(|(k, _)| env.get(k.as_str()).is_none())
		.collect();
	for (key, value) in env.as_object().into_iter().flatten() {
		if let Some(v) = value.as_str() {
			out.push((key.clone(), v.to_owned()));
		}
	}
	out
}

fn str_of(v: &Json) -> Result<&str, CallError> {
	v.as_str().ok_or_else(|| CallError::message("Expected a string argument"))
}

fn string_list(v: &Json) -> Result<Vec<String>, CallError> {
	v.as_array().ok_or_else(|| CallError::message("Expected a string array"))?.iter().map(|s| str_of(s).map(str::to_owned)).collect()
}

/// The terminal app from the `osxExec` setting; it becomes an `open -a` argument, so it must not look like an option.
fn terminal_app(settings: &Json) -> Result<String, CallError> {
	match settings["osxExec"].as_str().filter(|s| !s.is_empty()) {
		None => Ok(DEFAULT_TERMINAL.into()),
		Some(app) if app.starts_with('-') || app.contains('\0') => Err(CallError::message(format!("'{app}' not supported"))),
		Some(app) => Ok(app.into()),
	}
}

/// An absolute path of an existing directory (symlinks resolved).
fn directory(path: &str) -> Result<PathBuf, CallError> {
	let p = Path::new(path);
	match p.canonicalize() {
		Ok(c) if p.is_absolute() && c.is_dir() => Ok(c),
		_ => Err(CallError::message(format!("Not an existing directory: {path}"))),
	}
}

fn run(mut cmd: Command, app: &str) -> Result<(), CallError> {
	let out = cmd.output().map_err(|e| CallError::message(e.to_string()))?;
	if out.status.success() {
		return Ok(());
	}
	let stderr = String::from_utf8_lossy(&out.stderr);
	Err(CallError::message(match stderr.lines().next() {
		Some(line) => line.to_owned(),
		None => format!("Launching '{app}' failed with exit code {}", out.status.code().unwrap_or(-1)),
	}))
}

impl ServerChannel for Channel {
	fn call(&self, _ctx: &str, command: &str, arg: Value) -> BoxFuture<'static, Result<Value, CallError>> {
		let (this, command) = (Self::new(self.app_root.clone()), command.to_owned());
		let args = match arg.into_json() {
			Json::Array(a) => a,
			other => vec![other],
		};
		async move {
			// Spawning and waiting block; keep them off the main thread `vscode_message` runs on.
			tauri::async_runtime::spawn_blocking(move || this.handle(&command, &args))
				.await
				.map_err(|e| CallError::message(e.to_string()))?
				.map(|json| if json.is_null() { Value::Undefined } else { Value::from_json(json) })
		}
		.boxed()
	}

	fn listen(&self, _ctx: &str, event: &str, _arg: Value) -> Result<EventStream, CallError> {
		Err(CallError::message(format!("Event not found: {event}")))
	}
}

#[cfg(test)]
mod tests {
	use super::*;

	#[test]
	fn validates_arguments() {
		assert!(directory("relative/dir").is_err());
		assert!(directory("/definitely/not/here").is_err());
		assert!(directory(&std::env::temp_dir().to_string_lossy()).is_ok());
		assert_eq!(terminal_app(&json!({})).unwrap(), "Terminal.app");
		assert!(terminal_app(&json!({ "osxExec": "-a" })).is_err());
		let c = Channel::new(PathBuf::new());
		assert!(c.handle("runInTerminal", &[]).is_err());
		assert!(c.handle("runInTerminal", &[json!("t"), json!("/tmp")]).is_err());

		assert!(c.handle("runInTerminal", &[json!("t"), json!("/nope"), json!([]), json!({}), json!({})]).is_err());
		assert!(c.handle("runInTerminal", &[json!("t"), json!("/tmp"), json!([]), json!({}), json!({ "osxExec": "Foo.app" })]).is_err());
		assert!(c.handle("nope", &[]).is_err());
	}

	#[test]
	fn builds_osascript_and_ghostty_argv() {
		let args = osascript_args(Path::new("/h.scpt"), "", Path::new("/w"), &["a b".into()], &json!({ "K": "v", "U": null }));
		assert_eq!(args, ["/h.scpt", "-t", TITLE, "-w", "/w", "-a", "a b", "-e", "K=v", "-u", "U"]);
		let base = [("ELECTRON_RUN_AS_NODE", "1"), ("VSCODE_PID", "2"), ("VSCODE_PORTABLE", "p"), ("PATH", "/bin"), ("DROP", "x"), ("OVER", "o")]
			.map(|(k, v)| (k.to_owned(), v.to_owned()));
		let mut got = ghostty_env(base.into_iter(), &json!({ "DROP": null, "OVER": "n", "NEW": "1" }));
		got.sort();
		let want: Vec<_> = [("NEW", "1"), ("OVER", "n"), ("PATH", "/bin"), ("VSCODE_PORTABLE", "p")].map(|(k, v)| (k.to_owned(), v.to_owned())).into();
		assert_eq!(got, want);
	}
}
