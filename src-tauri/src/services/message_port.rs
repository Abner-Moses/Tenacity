//! Broker for the MessagePorts the workbench acquires (ROADMAP 4.1, W12). A MessagePort can't be
//! handed to another process, so each port is a Unix socket: the renderer's bytes go out through
//! `Port::send`, the peer's frames come back on the `Receiver` that `open` returns. The renderer opens a port
//! per `ipcMessagePort.acquire` (`vscode_port_open`/`vscode_port_send`); the process that owns the
//! other end (the extension host) claims it by nonce.
//!
//! Framing: 4-byte big-endian length, then the payload (opaque). The payload is whatever the port
//! carries; the broker never looks inside. The Node side will be our own shim (4.3), so we don't
//! mimic any upstream framing.
//! shortcut: one peer per port and no reconnect; a second connection is never accepted.

use std::collections::HashMap;
use std::io::{self, Read, Write};
use std::os::unix::fs::{DirBuilderExt, PermissionsExt};
use std::os::unix::net::{UnixListener, UnixStream};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::{Arc, Mutex};
use std::time::Duration;

/// macOS `sockaddr_un.sun_path` is 104 bytes including the NUL.
const MAX_SOCKET_PATH: usize = 103;
/// A bigger frame is a corrupt stream, not a message: don't allocate for it.
const MAX_FRAME: usize = 256 * 1024 * 1024;
/// How long an opened port waits for its process before it is closed.
#[cfg(not(test))]
const UNCLAIMED_TIMEOUT: Duration = Duration::from_secs(60);
#[cfg(test)]
const UNCLAIMED_TIMEOUT: Duration = Duration::from_millis(200);
const POLL: Duration = Duration::from_millis(20);

struct Shared {
	closed: AtomicBool,
	/// Dropped by `close`, which wakes the writer thread blocked on `recv`.
	to_peer: Mutex<Option<Sender<Vec<u8>>>>,
	stream: Mutex<Option<UnixStream>>,
	path: PathBuf,
}

impl Shared {
	/// Ends both directions: the reader gets EOF, the writer sees the flag, the accept loop stops.
	fn close(&self) {
		let first = !self.closed.swap(true, Ordering::SeqCst);
		self.to_peer.lock().unwrap().take();
		if let Some(stream) = self.stream.lock().unwrap().take() {
			let _ = stream.shutdown(std::net::Shutdown::Both);
		}
		// Only the first close: a later one must not unlink a socket another port bound there.
		if first {
			let _ = std::fs::remove_file(&self.path);
		}
	}
}

pub struct Port {
	shared: Arc<Shared>,
}

/// A private directory for the socket: `<user_data>/ports`, or one fixed per-user temp dir when
/// that would push the socket path past `sun_path`.
fn socket_dir(user_data: &Path, name: &str) -> io::Result<PathBuf> {
	let mut dir = user_data.join("ports");
	if dir.join(name).as_os_str().len() > MAX_SOCKET_PATH {
		// SAFETY: getuid has no preconditions.
		dir = std::env::temp_dir().join(format!("tenacity-ports-{}", unsafe { libc::getuid() }));
	}
	std::fs::DirBuilder::new().recursive(true).mode(0o700).create(&dir)?;
	// `create` leaves an existing dir as it is.
	std::fs::set_permissions(&dir, std::fs::Permissions::from_mode(0o700))?;
	Ok(dir)
}

/// Deletes `<pid>-*.sock` files whose process is gone (left by a crash or hard exit).
/// shortcut: swept once per process and only in the first window's dir; a dir that only a later
/// `socket_dir` fallback picks is not swept until the next run.
fn remove_stale(dir: &Path) {
	let Ok(entries) = std::fs::read_dir(dir) else { return };
	for entry in entries.flatten() {
		let name = entry.file_name();
		let stem = name.to_str().and_then(|n| n.strip_suffix(".sock"));
		// Old format `<12 hex>.sock`: no live instance creates it any more.
		if stem.is_some_and(|s| s.len() == 12 && s.bytes().all(|b| b.is_ascii_hexdigit())) {
			let _ = std::fs::remove_file(entry.path());
			continue;
		}
		let Some(pid) = stem.and_then(|s| s.split('-').next()?.parse::<i32>().ok()) else { continue };
		// SAFETY: signal 0 only checks existence; EPERM means the pid is alive (another user's).
		let gone = unsafe { libc::kill(pid, 0) } != 0 && io::Error::last_os_error().raw_os_error() == Some(libc::ESRCH);
		if gone {
			let _ = std::fs::remove_file(entry.path());
		}
	}
}

/// Environment variable with the socket path of a Node process's `process.parentPort` (`ipc.tenacityPort.ts`).
pub const PARENT_PORT_ENV: &str = "VSCODE_TENACITY_PARENT_PORT";

/// A parent-port message that hands a Node process a new port, by its socket path (`ipc.tenacityPort.ts`).
pub fn port_message(data: serde_json::Value, port: &Port) -> Vec<u8> {
	serde_json::json!({ "data": data, "ports": [port.path()] }).to_string().into_bytes()
}

/// Binds a socket with a random name (see `Port::path`) and returns right away. A background thread accepts one peer;
/// its frames arrive on the receiver, which disconnects when the port closes; with the receiver dropped, the peer's first
/// frame closes the port. Bytes passed to `Port::send` before the peer connects are queued.
pub fn open(user_data: &Path) -> io::Result<(Port, Receiver<Vec<u8>>)> {
	// The pid prefix lets a later run tell which leftover sockets are dead.
	let name = format!("{}-{}.sock", std::process::id(), &uuid::Uuid::new_v4().simple().to_string()[..8]);
	let dir = socket_dir(user_data, &name)?;
	static SWEPT: std::sync::Once = std::sync::Once::new();
	SWEPT.call_once(|| remove_stale(&dir));
	// No remove_file before bind: a name collision must fail, not replace a live socket.
	let path = dir.join(name);
	let listener = UnixListener::bind(&path)?;
	listener.set_nonblocking(true)?;
	let (to_peer, from_renderer) = mpsc::channel::<Vec<u8>>();
	let (to_renderer, from_peer) = mpsc::channel();
	let shared = Arc::new(Shared { closed: AtomicBool::new(false), to_peer: Mutex::new(Some(to_peer)), stream: Mutex::new(None), path });
	let broker = shared.clone();
	std::thread::spawn(move || {
		let stream = loop {
			if broker.closed.load(Ordering::SeqCst) {
				return;
			}
			match listener.accept() {
				Ok((stream, _)) => break stream,
				Err(e) if matches!(e.kind(), io::ErrorKind::WouldBlock | io::ErrorKind::Interrupted) => std::thread::sleep(POLL),
				Err(_) => return broker.close(),
			}
		};
		drop(listener);
		let _ = stream.set_nonblocking(false);
		let (Ok(mut reader), Ok(mut writer)) = (stream.try_clone(), stream.try_clone()) else { return broker.close() };
		*broker.stream.lock().unwrap() = Some(stream);
		if broker.closed.load(Ordering::SeqCst) {
			return broker.close();
		}
		let reading = broker.clone();
		std::thread::spawn(move || {
			while let Ok(frame) = read_frame(&mut reader) {
				if to_renderer.send(frame).is_err() {
					break;
				}
			}
			reading.close();
		});
		// `recv` fails once `close` drops the sender.
		while let Ok(frame) = from_renderer.recv() {
			if write_frame(&mut writer, &frame).is_err() {
				break;
			}
		}
		broker.close();
	});
	Ok((Port { shared }, from_peer))
}

impl Port {
	pub fn path(&self) -> &Path {
		&self.shared.path
	}

	/// Queues one message for the peer. Fails once the port is closed.
	pub fn send(&self, bytes: Vec<u8>) -> io::Result<()> {
		if self.shared.closed.load(Ordering::SeqCst) {
			return Err(io::ErrorKind::BrokenPipe.into());
		}
		match &*self.shared.to_peer.lock().unwrap() {
			Some(tx) => tx.send(bytes).map_err(|_| io::ErrorKind::BrokenPipe.into()),
			None => Err(io::ErrorKind::BrokenPipe.into()),
		}
	}

	#[cfg(test)]
	pub fn is_closed(&self) -> bool {
		self.shared.closed.load(Ordering::SeqCst)
	}

	pub fn close(&self) {
		self.shared.close();
	}
}

impl Drop for Port {
	fn drop(&mut self) {
		self.close();
	}
}

type PortMap = HashMap<(String, String), (Arc<Port>, bool)>;

/// Ports the renderer opened, by (window label, nonce), until their process exits.
#[derive(Default)]
pub struct Ports(Mutex<PortMap>);

impl Ports {
	pub fn remove(&self, label: &str, nonce: &str) {
		self.0.lock().unwrap().remove(&(label.to_owned(), nonce.to_owned()));
	}

	/// The port for `nonce`, waiting up to 10 s: the preload's `vscode_port_open` and the process's
	/// `start` are separate Tauri invokes and may arrive in either order. A port is claimed once:
	/// an already claimed one gives `None` at once.
	pub async fn claim(&self, label: &str, nonce: &str) -> Option<Arc<Port>> {
		for _ in 0..500 {
			if let Some((port, claimed)) = self.0.lock().unwrap().get_mut(&(label.to_owned(), nonce.to_owned())) {
				if std::mem::replace(claimed, true) {
					return None;
				}
				return Some(port.clone());
			}
			tokio::time::sleep(POLL).await;
		}
		None
	}

	#[cfg(test)]
	pub fn insert_for_test(&self, label: &str, nonce: &str, port: Port) {
		self.0.lock().unwrap().insert((label.into(), nonce.into()), (Arc::new(port), false));
	}

	/// Registers a port under (label, nonce), refusing a reused nonce; an unclaimed port is dropped after the timeout.
	fn register(self: &Arc<Self>, label: &str, nonce: &str, port: Port) -> Result<(), String> {
		let key = (label.to_owned(), nonce.to_owned());
		match self.0.lock().unwrap().entry(key.clone()) {
			std::collections::hash_map::Entry::Occupied(_) => return Err("port nonce already in use".into()),
			std::collections::hash_map::Entry::Vacant(slot) => slot.insert((Arc::new(port), false)),
		};
		let ports = self.clone();
		std::thread::spawn(move || {
			std::thread::sleep(UNCLAIMED_TIMEOUT);
			let mut map = ports.0.lock().unwrap();
			if map.get(&key).is_some_and(|(_, claimed)| !claimed) {
				map.remove(&key);
			}
		});
		Ok(())
	}

	fn get(&self, label: &str, nonce: &str) -> Option<Arc<Port>> {
		self.0.lock().unwrap().get(&(label.to_owned(), nonce.to_owned())).map(|(port, _)| port.clone())
	}
}

/// Nonces are UUIDs from the workbench; they name a registry entry, nothing else.
pub fn valid_nonce(nonce: &str) -> bool {
	(1..=64).contains(&nonce.len()) && nonce.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-')
}

/// Renderer: `ipcMessagePort.acquire` opens a port; the peer's frames arrive on `on_message`.
#[tauri::command]
pub async fn vscode_port_open(window: tauri::WebviewWindow, ports: tauri::State<'_, Arc<Ports>>, main: tauri::State<'_, crate::window_config::Main>, nonce: String, on_message: tauri::ipc::Channel<tauri::ipc::InvokeResponseBody>) -> Result<(), String> {
	if !valid_nonce(&nonce) {
		return Err("invalid port nonce".into());
	}
	let (ports, label) = (ports.inner().clone(), window.label().to_owned());
	let (port, rx) = open(&main.user_data_dir).map_err(|e| e.to_string())?;
	ports.register(&label, &nonce, port)?;
	std::thread::spawn(move || {
		for frame in rx {
			// An empty frame is the close signal (below), never a real message: skip it.
			if !frame.is_empty() && on_message.send(tauri::ipc::InvokeResponseBody::Raw(frame)).is_err() {
				break;
			}
		}
		// The Rust side is closed: an empty frame tells the preload to close its DOM port.
		let _ = on_message.send(tauri::ipc::InvokeResponseBody::Raw(Vec::new()));
		ports.remove(&label, &nonce);
	});
	Ok(())
}

/// Renderer: one message for the port named by the `nonce` header (raw body).
#[tauri::command]
pub fn vscode_port_send(window: tauri::WebviewWindow, ports: tauri::State<'_, Arc<Ports>>, request: tauri::ipc::Request<'_>) -> Result<(), String> {
	let tauri::ipc::InvokeBody::Raw(bytes) = request.body() else {
		return Err("vscode_port_send expects a raw binary body".into());
	};
	let nonce = request.headers().get("nonce").and_then(|v| v.to_str().ok()).filter(|n| valid_nonce(n)).ok_or("missing or invalid nonce")?;
	let port = ports.get(window.label(), nonce).ok_or("unknown port")?;
	port.send(bytes.clone()).map_err(|e| e.to_string())
}

fn write_frame(out: &mut impl Write, payload: &[u8]) -> io::Result<()> {
	let len = u32::try_from(payload.len()).map_err(|_| io::Error::new(io::ErrorKind::InvalidInput, "frame too large"))?;
	let mut frame = Vec::with_capacity(4 + payload.len());
	frame.extend_from_slice(&len.to_be_bytes());
	frame.extend_from_slice(payload);
	out.write_all(&frame)
}

fn read_frame(input: &mut impl Read) -> io::Result<Vec<u8>> {
	let mut header = [0u8; 4];
	input.read_exact(&mut header)?;
	let len = u32::from_be_bytes(header) as usize;
	if len > MAX_FRAME {
		return Err(io::Error::new(io::ErrorKind::InvalidData, "frame too large"));
	}
	let mut payload = vec![0u8; len];
	input.read_exact(&mut payload)?;
	Ok(payload)
}

#[cfg(test)]
mod tests {
	use super::*;
	use std::sync::mpsc::RecvTimeoutError;

	const WAIT: Duration = Duration::from_secs(5);

	fn temp(name: &str) -> PathBuf {
		let dir = std::env::temp_dir().join(format!("tn-mp-{name}-{}", std::process::id()));
		let _ = std::fs::remove_dir_all(&dir);
		std::fs::create_dir_all(&dir).unwrap();
		dir
	}

	fn connect(port: &Port) -> UnixStream {
		let stream = UnixStream::connect(port.path()).unwrap();
		stream.set_read_timeout(Some(WAIT)).unwrap();
		stream
	}

	#[test]
	fn port_message_carries_payload_and_socket() {
		let dir = temp("message");
		let (port, _rx) = open(&dir).unwrap();
		let v: serde_json::Value = serde_json::from_slice(&port_message("x".into(), &port)).unwrap();
		assert_eq!(v, serde_json::json!({ "data": "x", "ports": [port.path()] }));
		let v: serde_json::Value = serde_json::from_slice(&port_message(serde_json::Value::Null, &port)).unwrap();
		assert_eq!(v, serde_json::json!({ "data": null, "ports": [port.path()] }));
		std::fs::remove_dir_all(dir).unwrap();
	}

	#[tokio::test]
	async fn claim_waits_for_a_later_open() {
		let ports = Arc::new(Ports::default());
		let (port, _rx) = open(&temp("claim")).unwrap();
		let port = Arc::new(port);
		let late = ports.clone();
		let inserting = tokio::spawn(async move {
			tokio::time::sleep(Duration::from_millis(100)).await;
			late.0.lock().unwrap().insert(("w".into(), "n-1".into()), (port, false));
		});
		assert!(ports.claim("w", "n-1").await.is_some());
		assert!(ports.claim("w", "n-1").await.is_none(), "claimed once");
		assert!(ports.get("other-window", "n-1").is_none(), "other windows can't see it");
		inserting.await.unwrap();
		ports.remove("w", "n-1");
		assert!(ports.get("w", "n-1").is_none());
		assert!(valid_nonce("0a-F") && !valid_nonce("") && !valid_nonce("a/b") && !valid_nonce(&"a".repeat(65)));
	}

	#[tokio::test]
	async fn reused_nonce_is_refused_and_unclaimed_port_times_out() {
		let ports = Arc::new(Ports::default());
		let dir = temp("register");
		let (first, _r1) = open(&dir).unwrap();
		let (second, _r2) = open(&dir).unwrap();
		ports.register("w", "n-1", first).unwrap();
		assert!(ports.register("w", "n-1", second).is_err(), "duplicate nonce");
		ports.register("w", "n-2", open(&dir).unwrap().0).unwrap();
		let claimed = ports.claim("w", "n-1").await.unwrap();
		tokio::time::sleep(UNCLAIMED_TIMEOUT * 3).await;
		assert!(ports.get("w", "n-2").is_none(), "unclaimed port dropped");
		assert!(ports.get("w", "n-1").is_some(), "claimed port kept");
		drop(claimed);
		ports.remove("w", "n-1");
		std::fs::remove_dir_all(dir).unwrap();
	}

	#[test]
	fn stale_sockets_are_removed_live_ones_kept() {
		let dir = std::env::temp_dir().join(format!("tn-stale-{}", std::process::id()));
		std::fs::create_dir_all(&dir).unwrap();
		let live = dir.join(format!("{}-aaaa.sock", std::process::id()));
		let dead = dir.join("2147483646-bbbb.sock");
		let other = dir.join("notes.txt");
		let old = dir.join("a1b2c3d4e5f6.sock");
		for f in [&live, &dead, &other, &old] {
			std::fs::write(f, "").unwrap();
		}
		remove_stale(&dir);
		assert!(live.exists() && other.exists() && !dead.exists() && !old.exists());
		std::fs::remove_dir_all(&dir).unwrap();
	}

	#[test]
	fn echo_round_trip_both_ways() {
		let dir = temp("echo");
		let (port, from_peer) = open(&dir).unwrap();
		let mut peer = connect(&port);
		write_frame(&mut peer, b"hello").unwrap();
		write_frame(&mut peer, b"").unwrap();
		assert_eq!(from_peer.recv_timeout(WAIT).unwrap(), b"hello");
		assert_eq!(from_peer.recv_timeout(WAIT).unwrap(), b"");
		port.send(b"world".to_vec()).unwrap();
		assert_eq!(read_frame(&mut peer).unwrap(), b"world");
		// Echo: whatever the peer reads it sends back.
		port.send(vec![1, 2, 3]).unwrap();
		let echoed = read_frame(&mut peer).unwrap();
		write_frame(&mut peer, &echoed).unwrap();
		assert_eq!(from_peer.recv_timeout(WAIT).unwrap(), [1, 2, 3]);
		std::fs::remove_dir_all(dir).unwrap();
	}

	#[test]
	fn sends_before_the_peer_connects_are_queued() {
		let dir = temp("queued");
		let (port, _rx) = open(&dir).unwrap();
		port.send(b"early".to_vec()).unwrap();
		let mut peer = connect(&port);
		assert_eq!(read_frame(&mut peer).unwrap(), b"early");
		std::fs::remove_dir_all(dir).unwrap();
	}

	#[test]
	fn frames_split_across_reads() {
		let dir = temp("split");
		let (port, from_peer) = open(&dir).unwrap();
		let mut peer = connect(&port);
		let mut bytes = Vec::new();
		write_frame(&mut bytes, b"abcdef").unwrap();
		write_frame(&mut bytes, b"xy").unwrap();
		// One byte at a time, with pauses: header and payload both arrive in pieces.
		for b in &bytes {
			peer.write_all(&[*b]).unwrap();
			peer.flush().unwrap();
			std::thread::sleep(Duration::from_millis(2));
		}
		assert_eq!(from_peer.recv_timeout(WAIT).unwrap(), b"abcdef");
		assert_eq!(from_peer.recv_timeout(WAIT).unwrap(), b"xy");
		std::fs::remove_dir_all(dir).unwrap();
	}

	#[test]
	fn peer_close_closes_the_port_and_removes_the_socket() {
		let dir = temp("peer-close");
		let (port, from_peer) = open(&dir).unwrap();
		let path = port.path().to_path_buf();
		drop(connect(&port));
		assert_eq!(from_peer.recv_timeout(WAIT), Err(RecvTimeoutError::Disconnected));
		assert!(port.is_closed());
		assert!(!path.exists());
		assert!(port.send(vec![1]).is_err());
		std::fs::remove_dir_all(dir).unwrap();
	}

	#[test]
	fn renderer_close_closes_the_peer_and_removes_the_socket() {
		let dir = temp("renderer-close");
		let (port, from_peer) = open(&dir).unwrap();
		let path = port.path().to_path_buf();
		let mut peer = connect(&port);
		port.close();
		assert_eq!(read_frame(&mut peer).unwrap_err().kind(), io::ErrorKind::UnexpectedEof);
		assert_eq!(from_peer.recv_timeout(WAIT), Err(RecvTimeoutError::Disconnected));
		assert!(!path.exists());
		std::fs::remove_dir_all(dir).unwrap();
	}

	#[test]
	fn closing_before_any_peer_removes_the_socket() {
		let dir = temp("no-peer");
		let (port, _rx) = open(&dir).unwrap();
		let path = port.path().to_path_buf();
		assert!(path.exists());
		drop(port);
		assert!(!path.exists());
		std::fs::remove_dir_all(dir).unwrap();
	}

	#[test]
	fn long_user_data_path_falls_back_to_a_short_private_dir() {
		let dir = temp("long").join("x".repeat(120));
		std::fs::create_dir_all(&dir).unwrap();
		let (port, from_peer) = open(&dir).unwrap();
		assert!(port.path().as_os_str().len() <= MAX_SOCKET_PATH);
		assert!(!port.path().starts_with(&dir));
		let mut peer = connect(&port);
		write_frame(&mut peer, b"ok").unwrap();
		assert_eq!(from_peer.recv_timeout(WAIT).unwrap(), b"ok");
		drop(port);
		std::fs::remove_dir_all(dir).unwrap();
	}

	#[test]
	fn two_ports_never_share_a_path() {
		let dir = temp("distinct");
		let (a, _ra) = open(&dir).unwrap();
		let (b, _rb) = open(&dir).unwrap();
		assert_ne!(a.path(), b.path());
	}

	#[test]
	fn closing_twice_removes_the_file_once() {
		let dir = temp("twice");
		let (port, _rx) = open(&dir).unwrap();
		let path = port.path().to_path_buf();
		port.close();
		assert!(!path.exists());
		// Another socket bound at the same path must survive a second close.
		let _other = UnixListener::bind(&path).unwrap();
		port.close();
		drop(port);
		assert!(path.exists());
		let (fresh, _r2) = open(&dir).unwrap();
		assert_ne!(fresh.path(), path);
	}

	#[test]
	fn oversized_frame_header_is_rejected() {
		let mut bytes: &[u8] = &[0xff, 0xff, 0xff, 0xff];
		assert_eq!(read_frame(&mut bytes).unwrap_err().kind(), io::ErrorKind::InvalidData);
	}
}
