//! Loopback HTTP origin for webview iframes (W14): WebKit runs service workers only on http(s), not on
//! custom schemes. Port of `webviewProtocolProvider.ts`: serves three files of `pre/`, nothing else.
//! Guarded by an unguessable URL token and an exact `Host` check (blocks DNS rebinding).

use std::io::{ErrorKind, Read, Write};
use std::net::{Ipv4Addr, Ipv6Addr, TcpListener, TcpStream};
use std::path::Path;
use std::time::{Duration, Instant};

const PRE: &str = "out/vs/workbench/contrib/webview/browser/pre";
const MAX_HEADER: usize = 8 * 1024;
/// Webview ids are 52 chars of `[0-9a-v]`: `BigInt(hex).toString(32).padStart(52, '0')` (iframe.ts).
const HASH_LEN: usize = 52;
/// Total time allowed to receive one request head, so a trickling client can't hold a thread.
const HEAD_DEADLINE: Duration = Duration::from_secs(10);

/// Listeners on one free port of `127.0.0.1` and `::1`. `*.localhost` resolves to `::1` first, so leaving that side
/// unbound would let another local user take it. Only a machine without IPv6 gets the IPv4 one alone.
fn bind() -> std::io::Result<(u16, Vec<TcpListener>)> {
	for _ in 0..20 {
		let v4 = TcpListener::bind((Ipv4Addr::LOCALHOST, 0))?;
		let port = v4.local_addr()?.port();
		match TcpListener::bind((Ipv6Addr::LOCALHOST, port)) {
			Ok(v6) => return Ok((port, vec![v4, v6])),
			Err(e) if e.kind() == ErrorKind::AddrNotAvailable => return Ok((port, vec![v4])),
			Err(e) if e.kind() == ErrorKind::AddrInUse => continue,
			Err(e) => return Err(e),
		}
	}
	Err(ErrorKind::AddrInUse.into())
}

/// Binds the loopback addresses and serves in the background; returns the port and the URL token.
pub fn start(app_root: &Path) -> std::io::Result<(u16, String)> {
	let (port, listeners) = bind()?;
	let token = uuid::Uuid::new_v4().simple().to_string();
	for listener in listeners {
		let (dir, t) = (app_root.join(PRE), token.clone());
		std::thread::spawn(move || {
			for stream in listener.incoming().flatten() {
				let (dir, t) = (dir.clone(), t.clone());
				std::thread::spawn(move || {
					let _ = handle(stream, &dir, &t, port);
				});
			}
		});
	}
	Ok((port, token))
}

fn handle(mut stream: TcpStream, dir: &Path, token: &str, port: u16) -> std::io::Result<()> {
	stream.set_read_timeout(Some(Duration::from_secs(5)))?;
	stream.set_write_timeout(Some(Duration::from_secs(5)))?;
	let deadline = Instant::now() + HEAD_DEADLINE;
	let mut buf = Vec::new();
	let mut chunk = [0u8; 1024];
	while !buf.windows(4).any(|w| w == b"\r\n\r\n") {
		let n = stream.read(&mut chunk)?;
		if n == 0 || Instant::now() > deadline || buf.len() + n > MAX_HEADER {
			return Ok(()); // closed, or too large: drop
		}
		buf.extend_from_slice(&chunk[..n]);
	}
	let (status, headers, body) = respond(&String::from_utf8_lossy(&buf), dir, token, port);
	let head = format!("HTTP/1.1 {status}\r\n{headers}Content-Length: {}\r\nCache-Control: no-store\r\nConnection: close\r\n\r\n", body.len());
	stream.write_all(head.as_bytes())?;
	if !body.is_empty() && !buf.starts_with(b"HEAD ") {
		stream.write_all(&body)?;
	}
	Ok(())
}

/// (status line, extra headers, body) for one request head.
fn respond(head: &str, dir: &Path, token: &str, port: u16) -> (&'static str, String, Vec<u8>) {
	let not_found = ("404 Not Found", String::new(), Vec::new());
	let mut lines = head.split("\r\n");
	let mut request = lines.next().unwrap_or_default().split(' ');
	let (method, target) = (request.next().unwrap_or_default(), request.next().unwrap_or_default());
	if method != "GET" && method != "HEAD" {
		return ("405 Method Not Allowed", "Allow: GET, HEAD\r\n".into(), Vec::new());
	}
	let host = lines.take_while(|l| !l.is_empty()).find_map(|l| l.split_once(':').filter(|(k, _)| k.eq_ignore_ascii_case("host")).map(|(_, v)| v.trim()));
	if !host.is_some_and(|h| host_ok(h, port)) {
		return not_found;
	}
	let (path, query) = target.split_once('?').unwrap_or((target, ""));
	let Some((given, name)) = path.strip_prefix('/').and_then(|p| p.split_once('/')) else { return not_found };
	if given != token {
		return not_found;
	}
	let mime = match name {
		"index.html" | "fake.html" => "text/html; charset=utf-8",
		"service-worker.js" => "text/javascript; charset=utf-8",
		_ => return not_found,
	};
	let Ok(body) = std::fs::read(dir.join(name)) else { return not_found };
	let mut headers = format!("Content-Type: {mime}\r\nCross-Origin-Resource-Policy: cross-origin\r\n");
	// `COI.getHeadersFromQuery`: vscode-coi=1 COOP, 2 COEP, 3 both.
	let coi = query.split('&').find_map(|p| p.strip_prefix("vscode-coi=")).unwrap_or_default();
	if coi == "1" || coi == "3" {
		headers.push_str("Cross-Origin-Opener-Policy: same-origin\r\n");
	}
	if coi == "2" || coi == "3" {
		headers.push_str("Cross-Origin-Embedder-Policy: require-corp\r\n");
	}
	("200 OK", headers, body)
}

/// `<52 chars of [0-9a-v]>.localhost:<port>`, exactly.
pub(crate) fn host_ok(host: &str, port: u16) -> bool {
	host.strip_suffix(&format!(".localhost:{port}")).is_some_and(|h| h.len() == HASH_LEN && h.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'v')))
}


#[cfg(test)]
mod tests {
	use super::*;
	use std::path::PathBuf;

	fn get(port: u16, raw: &str) -> String {
		let mut s = TcpStream::connect((Ipv4Addr::LOCALHOST, port)).unwrap();
		s.write_all(raw.as_bytes()).unwrap();
		let mut out = String::new();
		let _ = s.read_to_string(&mut out);
		out
	}

	fn setup() -> (PathBuf, u16, String, String) {
		let root = std::env::temp_dir().join(format!("tenacity-webview-{}", uuid::Uuid::new_v4().simple()));
		let pre = root.join(PRE);
		std::fs::create_dir_all(&pre).unwrap();
		for f in ["index.html", "fake.html", "service-worker.js", "other.js"] {
			std::fs::write(pre.join(f), f).unwrap();
		}
		let (port, token) = start(&root).unwrap();
		let host = format!("{}.localhost:{port}", "0189".repeat(13));
		(root, port, token, host)
	}

	fn req(port: u16, path: &str, host: &str) -> String {
		get(port, &format!("GET {path} HTTP/1.1\r\nHost: {host}\r\n\r\n"))
	}

	#[test]
	fn serves_allowed_files_with_headers() {
		let (_r, port, t, host) = setup();
		let ok = req(port, &format!("/{t}/index.html?vscode-coi=3"), &host);
		assert!(ok.starts_with("HTTP/1.1 200"), "{ok}");
		assert!(ok.contains("Cross-Origin-Resource-Policy: cross-origin") && ok.contains("Cross-Origin-Opener-Policy: same-origin") && ok.contains("Cross-Origin-Embedder-Policy: require-corp"));
		assert!(ok.ends_with("index.html"));
		let sw = req(port, &format!("/{t}/service-worker.js"), &host);
		assert!(sw.contains("text/javascript") && !sw.contains("Opener-Policy"));
		assert!(req(port, &format!("/{t}/fake.html"), &host).starts_with("HTTP/1.1 200"));
		let head = get(port, &format!("HEAD /{t}/index.html HTTP/1.1\r\nHost: {host}\r\n\r\n"));
		assert!(head.starts_with("HTTP/1.1 200") && !head.ends_with("index.html"));
	}

	#[test]
	fn holds_the_ipv6_side_too() {
		if TcpListener::bind((Ipv6Addr::LOCALHOST, 0)).is_err() {
			return; // no IPv6 on this machine
		}
		let (_r, port, ..) = setup();
		assert!(TcpStream::connect((Ipv6Addr::LOCALHOST, port)).is_ok());
		assert_eq!(TcpListener::bind((Ipv6Addr::LOCALHOST, port)).unwrap_err().kind(), ErrorKind::AddrInUse);
	}

	#[test]
	fn rejects_bad_token_names_and_methods() {
		let (_r, port, t, host) = setup();
		for path in [
			"/index.html".to_string(),
			"/wrong/index.html".to_string(),
			format!("/{t}/other.js"),
			format!("/{t}/../index.html"),
			format!("/{t}/%2e%2e/index.html"),
			format!("/{t}//index.html"),
			format!("//{t}/index.html"),
			format!("/{t}/..\\index.html"),
			format!("/{t}/"),
		] {
			assert!(req(port, &path, &host).starts_with("HTTP/1.1 404"), "{path}");
		}
		let post = get(port, &format!("POST /{t}/index.html HTTP/1.1\r\nHost: {host}\r\n\r\n"));
		assert!(post.starts_with("HTTP/1.1 405"));
	}

	#[test]
	fn host_must_match_exactly() {
		let (_r, port, t, _) = setup();
		let path = format!("/{t}/index.html");
		let h = "0189".repeat(13);
		for host in [format!("localhost:{port}"), format!("127.0.0.1:{port}"), format!("evil.com:{port}"), format!("{h}.localhost:1"), format!("{h}.localhost"), format!("{}.localhost:{port}", "A2".repeat(26)), format!("{}.localhost:{port}", "w".repeat(52)), format!("{}.localhost:{port}", "z".repeat(52)), format!("{}.localhost:{port}", "v".repeat(51)), format!("x{h}.localhost:{port}"), format!("{h}.localhost:{port}.evil.com")] {
			assert!(req(port, &path, &host).starts_with("HTTP/1.1 404"), "{host}");
		}
		assert!(get(port, &format!("GET {path} HTTP/1.1\r\n\r\n")).starts_with("HTTP/1.1 404"));
	}

	#[test]
	fn host_alphabet_is_base32_digits_0_to_v() {
		assert!(host_ok(&format!("{}.localhost:9", "0189".repeat(13)), 9));
		assert!(host_ok(&format!("{}.localhost:9", "v".repeat(52)), 9));
		assert!(!host_ok(&format!("{}.localhost:9", "w".repeat(52)), 9));
	}

	#[test]
	fn drops_oversized_headers() {
		let (_r, port, t, host) = setup();
		let big = format!("GET /{t}/index.html HTTP/1.1\r\nHost: {host}\r\nX: {}\r\n\r\n", "a".repeat(MAX_HEADER));
		assert!(get(port, &big).is_empty());
	}
}
