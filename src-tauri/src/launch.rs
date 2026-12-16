//! Single instance: a second `tenacity <folder>` hands its folder to the running app and exits.
//! Upstream does this over `main.sock` and the `launch` IPC channel (`launchMainService.ts`).
//! shortcut: macOS only (Unix socket); a plain JSON line instead of upstream's IPC, no new crate.

use std::io::{BufRead, BufReader, Read, Write};
use std::os::unix::net::{UnixListener, UnixStream};
use std::path::{Path, PathBuf};

use crate::window_config::{FileArg, Launch};

pub enum Claim {
	/// No app was running: this process owns the socket.
	First(UnixListener),
	/// An app answered: send it the folder.
	Running(UnixStream),
}

pub fn claim(socket: &Path) -> std::io::Result<Claim> {
	// Two launches at the same moment must not both see a stale socket and both become First.
	// The lock only needs to cover the claim: once bound, the socket answers `connect`. flock is
	// released by the kernel if the process dies.
	let lock = std::fs::File::create(socket.with_extension("sock.lock"))?;
	lock.lock()?;
	match UnixListener::bind(socket) {
		Ok(listener) => Ok(Claim::First(listener)),
		Err(e) if e.kind() == std::io::ErrorKind::AddrInUse => match UnixStream::connect(socket) {
			Ok(stream) => Ok(Claim::Running(stream)),
			// Stale file of a crashed app: take over.
			Err(_) => {
				std::fs::remove_file(socket)?;
				UnixListener::bind(socket).map(Claim::First)
			}
		},
		Err(e) => Err(e),
	}
}

/// One JSON line: `{"folder": "<absolute path>" | null, "files": [{"path", "line", "col"}...]}`; both empty just focuses
/// the window. Plain paths, not `IPath`s: the receiver rebuilds the `IPath`s, so a local process can't inject URIs.
pub fn send(mut stream: UnixStream, launch: &Launch) -> std::io::Result<()> {
	// A non-UTF-8 path can't be put in JSON.
	let folder = launch.folder.as_deref().map(|f| f.to_str().ok_or_else(|| std::io::Error::new(std::io::ErrorKind::InvalidInput, "folder path is not valid UTF-8"))).transpose()?;
	let files: Vec<_> = launch.files.iter().map(|f| serde_json::json!({ "path": f.path, "line": f.selection.map(|s| s.0), "col": f.selection.map(|s| s.1) })).collect();
	writeln!(stream, "{}", serde_json::json!({ "folder": folder, "files": files }))
}

/// Only absolute paths are kept (the sender normalizes them).
fn parse(line: &str) -> Option<Launch> {
	let message: serde_json::Value = serde_json::from_str(line).ok()?;
	let absolute = |v: Option<&serde_json::Value>| v.and_then(|v| v.as_str()).map(PathBuf::from).filter(|p| p.is_absolute());
	let number = |f: &serde_json::Value, k| f.get(k).and_then(|n| n.as_u64()).and_then(|n| u32::try_from(n).ok());
	let files = message.get("files").and_then(|f| f.as_array()).into_iter().flatten();
	Some(Launch {
		folder: absolute(message.get("folder")),
		files: files.filter_map(|f| Some(FileArg { path: absolute(f.get("path"))?, selection: number(f, "line").map(|l| (l, number(f, "col").unwrap_or(1))) })).collect(),
	})
}

/// Calls `on_message` for every well-formed message, on a background thread.
pub fn serve(listener: UnixListener, on_message: impl Fn(Launch) + Send + 'static) {
	std::thread::spawn(move || {
		for stream in listener.incoming().flatten() {
			// A client that never writes must not block every later launch.
			let _ = stream.set_read_timeout(Some(std::time::Duration::from_secs(5)));
			let mut line = String::new();
			if BufReader::new(stream.take(1 << 20)).read_line(&mut line).is_ok()
				&& let Some(launch) = parse(&line)
			{
				on_message(launch);
			}
		}
	});
}

#[cfg(test)]
mod tests {
	use super::*;

	fn socket(name: &str) -> PathBuf {
		// Unique per call: another test run on the machine (same pid after reuse) must not share the path.
		let nanos = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_nanos();
		std::env::temp_dir().join(format!("tenacity-{name}-{}-{nanos}.sock", std::process::id()))
	}

	/// A leftover file at the socket path with nobody listening. Not made by binding a listener and dropping
	/// it: a child process spawned by a parallel test inherits that fd until exec, so connect() would succeed.
	fn stale_file(path: &Path) {
		std::fs::File::create(path).unwrap();
	}

	#[test]
	fn message_round_trip() {
		let launch = Launch { folder: Some("/a/b".into()), files: vec![FileArg { path: "/a/c.ts".into(), selection: Some((2, 1)) }] };
		assert_eq!(parse(r#"{"folder":"/a/b","files":[{"path":"/a/c.ts","line":2,"col":1},{"path":"rel.ts"},{"path":"/a/d.ts","line":null}]}"#).unwrap().files.len(), 2);
		assert_eq!(parse(r#"{"folder":"/a/b","files":[{"path":"/a/c.ts","line":2,"col":1}]}"#), Some(launch));
		assert_eq!(parse(r#"{"folder":"rel"}"#), Some(Launch::default()));
		assert_eq!(parse("{}"), Some(Launch::default()));
		assert_eq!(parse("nope"), None);
	}

	#[test]
	fn non_utf8_folder_is_an_error() {
		use std::os::unix::ffi::OsStrExt;
		let (a, _b) = UnixStream::pair().unwrap();
		let bad = Path::new(std::ffi::OsStr::from_bytes(b"/a/\xff"));
		assert!(send(a, &Launch { folder: Some(bad.into()), files: vec![] }).is_err());
	}

	#[test]
	fn stale_socket_is_replaced() {
		let path = socket("stale");
		stale_file(&path);
		assert!(matches!(claim(&path), Ok(Claim::First(_))));
		std::fs::remove_file(&path).unwrap();
		std::fs::remove_file(path.with_extension("sock.lock")).unwrap();
	}

	#[test]
	fn simultaneous_launches_have_one_first() {
		let path = socket("race");
		stale_file(&path);
		let barrier = std::sync::Arc::new(std::sync::Barrier::new(8));
		let claims: Vec<_> = (0..8)
			.map(|_| {
				let (path, barrier) = (path.clone(), barrier.clone());
				std::thread::spawn(move || {
					barrier.wait();
					claim(&path).unwrap()
				})
			})
			.collect::<Vec<_>>()
			.into_iter()
			.map(|t| t.join().unwrap())
			.collect();
		assert_eq!(claims.iter().filter(|c| matches!(c, Claim::First(_))).count(), 1);
		std::fs::remove_file(&path).unwrap();
		std::fs::remove_file(path.with_extension("sock.lock")).unwrap();
	}

	#[test]
	fn second_launch_reaches_first() {
		let path = socket("second");
		let Ok(Claim::First(listener)) = claim(&path) else { panic!("first claim") };
		let (tx, rx) = std::sync::mpsc::channel();
		serve(listener, move |launch| tx.send(launch.folder).unwrap());
		let Ok(Claim::Running(stream)) = claim(&path) else { panic!("second claim") };
		send(stream, &Launch { folder: Some("/x/y".into()), files: vec![] }).unwrap();
		assert_eq!(rx.recv_timeout(std::time::Duration::from_secs(5)).unwrap(), Some(std::path::PathBuf::from("/x/y")));
		std::fs::remove_file(&path).unwrap();
		std::fs::remove_file(path.with_extension("sock.lock")).unwrap();
	}
}
