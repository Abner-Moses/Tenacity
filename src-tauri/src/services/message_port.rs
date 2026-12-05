//! Broker for the MessagePorts the workbench acquires (ROADMAP 4.1, W12). A MessagePort can't be
//! handed to another process, so each port is a Unix socket: the renderer's bytes go out through
//! `Port::send`, the peer's frames come back on the `Sender` given to `open`. Slice 3 wires it to
//! `ipc.rs`; until then only the tests call it.
//!
//! Framing: 4-byte big-endian length, then the payload (opaque). The payload is whatever the port
//! carries; the broker never looks inside.
//! shortcut: one peer per port and no reconnect; a second connection is never accepted.

use std::io::{self, Read, Write};
use std::os::unix::fs::DirBuilderExt;
use std::os::unix::net::{UnixListener, UnixStream};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, RecvTimeoutError, Sender};
use std::sync::{Arc, Mutex};
use std::time::Duration;

/// macOS `sockaddr_un.sun_path` is 104 bytes including the NUL.
const MAX_SOCKET_PATH: usize = 103;
/// A bigger frame is a corrupt stream, not a message: don't allocate for it.
const MAX_FRAME: usize = 256 * 1024 * 1024;
const POLL: Duration = Duration::from_millis(20);

struct Shared {
	closed: AtomicBool,
	stream: Mutex<Option<UnixStream>>,
	path: PathBuf,
}

impl Shared {
	/// Ends both directions: the reader gets EOF, the writer sees the flag, the accept loop stops.
	fn close(&self) {
		self.closed.store(true, Ordering::SeqCst);
		if let Some(stream) = self.stream.lock().unwrap().take() {
			let _ = stream.shutdown(std::net::Shutdown::Both);
		}
		let _ = std::fs::remove_file(&self.path);
	}
}

pub struct Port {
	to_peer: Sender<Vec<u8>>,
	shared: Arc<Shared>,
}

/// A private directory for the socket: `<user_data>/ports`, or a short temp dir when that would
/// push the socket path past `sun_path`.
fn socket_dir(user_data: &Path, name: &str) -> io::Result<PathBuf> {
	let mut dir = user_data.join("ports");
	if dir.join(name).as_os_str().len() > MAX_SOCKET_PATH {
		dir = std::env::temp_dir().join(format!("tenacity-{}", &uuid::Uuid::new_v4().simple().to_string()[..8]));
	}
	std::fs::DirBuilder::new().recursive(true).mode(0o700).create(&dir)?;
	Ok(dir)
}

/// Binds the socket for port `id` and returns right away. A background thread accepts one peer;
/// frames it sends go to `to_renderer`, which disconnects when the port closes. Bytes passed to
/// `Port::send` before the peer connects are queued.
pub fn open(user_data: &Path, id: u32, to_renderer: Sender<Vec<u8>>) -> io::Result<Port> {
	let name = format!("{id}.sock");
	let path = socket_dir(user_data, &name)?.join(name);
	let _ = std::fs::remove_file(&path);
	let listener = UnixListener::bind(&path)?;
	listener.set_nonblocking(true)?;
	let shared = Arc::new(Shared { closed: AtomicBool::new(false), stream: Mutex::new(None), path });
	let (to_peer, from_renderer) = mpsc::channel::<Vec<u8>>();
	let broker = shared.clone();
	std::thread::spawn(move || {
		let stream = loop {
			if broker.closed.load(Ordering::SeqCst) {
				return;
			}
			match listener.accept() {
				Ok((stream, _)) => break stream,
				Err(e) if e.kind() == io::ErrorKind::WouldBlock => std::thread::sleep(POLL),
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
		loop {
			match from_renderer.recv_timeout(POLL) {
				Ok(frame) => {
					if write_frame(&mut writer, &frame).is_err() {
						break;
					}
				}
				Err(RecvTimeoutError::Timeout) if !broker.closed.load(Ordering::SeqCst) => {}
				Err(_) => break,
			}
		}
		broker.close();
	});
	Ok(Port { to_peer, shared })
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
		self.to_peer.send(bytes).map_err(|_| io::ErrorKind::BrokenPipe.into())
	}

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
	use std::sync::mpsc::Receiver;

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

	fn open_in(dir: &Path) -> (Port, Receiver<Vec<u8>>) {
		let (tx, rx) = mpsc::channel();
		(open(dir, 1, tx).unwrap(), rx)
	}

	#[test]
	fn echo_round_trip_both_ways() {
		let dir = temp("echo");
		let (port, from_peer) = open_in(&dir);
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
		let (port, _rx) = open_in(&dir);
		port.send(b"early".to_vec()).unwrap();
		let mut peer = connect(&port);
		assert_eq!(read_frame(&mut peer).unwrap(), b"early");
		std::fs::remove_dir_all(dir).unwrap();
	}

	#[test]
	fn frames_split_across_reads() {
		let dir = temp("split");
		let (port, from_peer) = open_in(&dir);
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
		let (port, from_peer) = open_in(&dir);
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
		let (port, from_peer) = open_in(&dir);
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
		let (port, _rx) = open_in(&dir);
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
		let (port, from_peer) = open_in(&dir);
		assert!(port.path().as_os_str().len() <= MAX_SOCKET_PATH);
		assert!(!port.path().starts_with(&dir));
		let mut peer = connect(&port);
		write_frame(&mut peer, b"ok").unwrap();
		assert_eq!(from_peer.recv_timeout(WAIT).unwrap(), b"ok");
		let socket_dir = port.path().parent().unwrap().to_path_buf();
		drop(port);
		std::fs::remove_dir_all(socket_dir).unwrap();
		std::fs::remove_dir_all(dir).unwrap();
	}

	#[test]
	fn oversized_frame_header_is_rejected() {
		let mut bytes: &[u8] = &[0xff, 0xff, 0xff, 0xff];
		assert_eq!(read_frame(&mut bytes).unwrap_err().kind(), io::ErrorKind::InvalidData);
	}
}
