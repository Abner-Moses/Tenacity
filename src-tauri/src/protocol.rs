//! `vscode-file://vscode-app/<absolute path>`: serves the app's own files to the workbench.
//! Port of `handleResourceRequest` in
//! `src/vs/platform/protocol/electron-main/protocolMainService.ts`: only files under a valid
//! root are served; anything else is refused.

use std::borrow::Cow;
use std::path::{Component, Path, PathBuf};

use percent_encoding::percent_decode_str;
use tauri::http::{Request, Response, StatusCode, header};

/// The one host of the scheme (`VSCODE_AUTHORITY` in `network.ts`).
const HOST: &str = "vscode-app";

/// Maps the request path to a file on disk, or `None` when it is outside every root.
/// Paths are normalized lexically (`..` resolved), like upstream's `normalize()`.
pub fn resolve(url_path: &str, roots: &[PathBuf]) -> Option<PathBuf> {
	let decoded = percent_decode_str(url_path).decode_utf8().ok()?;
	let path = normalize(Path::new(decoded.as_ref()));
	roots.iter().any(|root| path.starts_with(root)).then_some(path)
}

/// Whether a frame may navigate to `vscode-file://<host><url_path>`: only to exactly one of `pages`.
pub fn allowed_page(host: Option<&str>, url_path: &str, pages: &[PathBuf]) -> bool {
	host == Some(HOST) && resolve(url_path, pages).is_some_and(|p| pages.contains(&p))
}

/// Resolves `.` and `..` lexically and drops a trailing slash, like node's `path.normalize`.
pub fn normalize(path: &Path) -> PathBuf {
	let mut out = PathBuf::new();
	for part in path.components() {
		match part {
			Component::ParentDir => {
				out.pop();
			}
			Component::CurDir => {}
			other => out.push(other),
		}
	}
	out
}

pub fn handle(request: Request<Vec<u8>>, roots: &[PathBuf]) -> Response<Cow<'static, [u8]>> {
	let reply = |status: StatusCode, mime: &str, body: Vec<u8>| {
		Response::builder()
			.status(status)
			.header(header::CONTENT_TYPE, mime)
			// The workbench loads ES modules and fonts with CORS; WKWebView enforces it. Only the
			// workbench's own origin may read these files (upstream relies on Electron's same-origin scheme).
			.header(header::ACCESS_CONTROL_ALLOW_ORIGIN, "vscode-file://vscode-app")
			.body(Cow::Owned(body))
			.unwrap()
	};
	let Some(path) = resolve(request.uri().path(), roots).filter(|_| request.uri().host() == Some(HOST)) else {
		eprintln!("vscode-file: refused {}", request.uri());
		return reply(StatusCode::FORBIDDEN, "text/plain", Vec::new());
	};
	match std::fs::read(&path) {
		Ok(bytes) => reply(StatusCode::OK, mime_type(&path), bytes),
		Err(_) => reply(StatusCode::NOT_FOUND, "text/plain", Vec::new()),
	}
}

fn mime_type(path: &Path) -> &'static str {
	match path.extension().and_then(|e| e.to_str()).unwrap_or_default() {
		"html" => "text/html",
		"js" | "mjs" => "text/javascript",
		"css" => "text/css",
		"json" | "map" => "application/json",
		"svg" => "image/svg+xml",
		"png" => "image/png",
		"jpg" | "jpeg" => "image/jpeg",
		"gif" => "image/gif",
		"webp" => "image/webp",
		"ttf" => "font/ttf",
		"woff" => "font/woff",
		"woff2" => "font/woff2",
		"wasm" => "application/wasm",
		"txt" | "md" => "text/plain",
		_ => "application/octet-stream",
	}
}

#[cfg(test)]
mod tests {
	use super::*;

	#[test]
	fn only_serves_files_under_a_root() {
		let roots = [PathBuf::from("/app"), PathBuf::from("/Users/me/.tenacity-oss/extensions")];
		assert_eq!(resolve("/app/out/vs/code/workbench.html", &roots), Some(PathBuf::from("/app/out/vs/code/workbench.html")));
		assert_eq!(resolve("/Users/me/.tenacity-oss/extensions/a%20b/x.js", &roots), Some(PathBuf::from("/Users/me/.tenacity-oss/extensions/a b/x.js")));
		assert_eq!(resolve("/app/../etc/passwd", &roots), None);
		assert_eq!(resolve("/app/%2e%2e/etc/passwd", &roots), None);
		assert_eq!(resolve("/application/x.js", &roots), None, "prefix of a root name is not the root");
		assert_eq!(resolve("/etc/passwd", &roots), None);
	}

	#[test]
	fn frames_only_navigate_to_our_pages() {
		let pages = [PathBuf::from("/My App/out/workbench.html")];
		assert!(allowed_page(Some("vscode-app"), "/My%20App/out/workbench.html", &pages));
		assert!(!allowed_page(Some("vscode-app"), "/My%20App/out/other.html", &pages));
		assert!(!allowed_page(Some("vscode-app"), "/My%20App/out/workbench.html/x.html", &pages));
		assert!(!allowed_page(Some("evil"), "/My%20App/out/workbench.html", &pages));
	}
}
