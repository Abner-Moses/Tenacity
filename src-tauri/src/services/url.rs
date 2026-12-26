//! `tenacity://` URLs (upstream `ElectronURLListener` + the `url` channel in `app.ts`).
//! macOS hands the URL over as `RunEvent::Opened`; main passes it to the workbench's `urlHandler`
//! channel (`URLHandlerChannel.handleURL`), retrying while the workbench is not listening yet.
// shortcut: macOS only (RunEvent::Opened). Every URL goes to the focused window; the `windowId=`
// routing of upstream's `URLHandlerRouter` is not ported.

use std::future::Future;
use std::path::Path;
use std::sync::Mutex;
use std::time::Duration;

use futures::future::{BoxFuture, FutureExt, join_all};
use percent_encoding::percent_decode_str;
use serde_json::{Value as Json, json};
use tauri::{AppHandle, Manager, Url};
use tauri_plugin_dialog::{DialogExt, MessageDialogButtons, MessageDialogKind};
use vscode_ipc::{CallError, ServerChannel, Value};

use crate::ipc::Windows;
use crate::window_config::Main;

/// Upstream gives up after 10 retries, 500 ms apart.
const RETRIES: u32 = 10;
const RETRY_DELAY: Duration = Duration::from_millis(500);

/// URLs waiting for a connected workbench, oldest first.
#[derive(Default)]
pub struct Urls(Mutex<Vec<Url>>);

impl Urls {
	/// Every waiting URL once a workbench is `connected`; until then they stay.
	fn take(&self, connected: bool) -> Vec<Url> {
		if connected { std::mem::take(&mut *self.0.lock().unwrap()) } else { Vec::new() }
	}
}

/// `URI.toJSON()` shape: `UriComponents` with the percent-escapes decoded, like `URI.parse` does.
fn uri_components(url: &Url) -> Json {
	let decode = |s: &str| percent_decode_str(s).decode_utf8_lossy().into_owned();
	json!({
		"$mid": 1,
		"scheme": url.scheme(),
		"authority": decode(url.authority()),
		"path": decode(url.path()),
		"query": decode(url.query().unwrap_or("")),
		"fragment": decode(url.fragment().unwrap_or("")),
	})
}

/// The `handleURL` arguments upstream's `urlService.open(uri, { originalUrl })` sends.
fn handle_url_args(url: &Url) -> Json {
	json!([uri_components(url), { "originalUrl": url.as_str() }])
}

/// Sends the URLs through `call` (true = handled) in order. Each is retried on its own after `delay`, so one
/// the workbench refuses doesn't hold up the others.
async fn deliver<Fut: Future<Output = bool>>(urls: &[Url], call: impl Fn(&Url) -> Fut, delay: Duration) {
	join_all(urls.iter().map(async |url| {
		for _ in 0..RETRIES {
			if call(url).await {
				return;
			}
			tokio::time::sleep(delay).await;
		}
		if !call(url).await {
			eprintln!("Tenacity: giving up on {url} after {RETRIES} retries");
		}
	}))
	.await;
}

/// upstream `getWindowOpenableFromProtocolUrl`: `tenacity://file/<path>` opens that file or folder
/// (a `.code-workspace` file opens as workspace; `open_files::classify` decides). Other hosts: None.
fn file_url(authority: &str, path: &str) -> Option<Url> {
	if authority != "file" || path.is_empty() {
		return None;
	}
	Url::from_file_path(path).ok()
}

/// upstream `shouldBlockOpenable`: the warning shown before a `tenacity://file/...` link opens a local path.
fn confirm_open_message(path: &Path, product: &str) -> String {
	let what = if path.extension().is_some_and(|e| e == "code-workspace") { "this workspace file" } else { "this file or folder" };
	format!(
		"An external application wants to open '{}' in {product}. Do you want to open {what}?\n\nIf you did not initiate this request, it may represent an attempted attack on your system. Unless you took an explicit action to initiate this request, you should press 'No'",
		path.display().to_string().replace(|c: char| c.is_control(), "?")
	)
}

/// Queues `urls` and sends them if the workbench has connected (else `vscode_hello` flushes).
/// `tenacity://file/...` links open the file directly instead, after the user says Yes.
// shortcut: always asks; `security.promptForLocalFileProtocolHandling` is not read and the dialog has no
// "Allow opening local paths without asking" checkbox (tauri-plugin-dialog has none). Read the setting if users ask.
pub fn handle(app: &AppHandle, urls: impl IntoIterator<Item = Url>) {
	let (files, urls): (Vec<_>, Vec<_>) = urls
		.into_iter()
		.map(|u| (file_url(u.host_str().unwrap_or(""), &percent_decode_str(u.path()).decode_utf8_lossy()), u))
		.partition(|(f, _)| f.is_some());
	app.state::<Urls>().0.lock().unwrap().extend(urls.into_iter().map(|(_, u)| u));
	flush(app);
	let product = app.state::<Main>().product["nameShort"].as_str().unwrap_or("Tenacity").to_owned();
	for file in files.into_iter().filter_map(|(f, _)| f) {
		let Ok(path) = file.to_file_path() else { continue };
		let app = app.clone();
		// Non-blocking `show`: this runs on the main thread (RunEvent::Opened), where blocking_show would deadlock.
		let mut dialog = app
			.dialog()
			.message(confirm_open_message(&path, &product))
			.kind(MessageDialogKind::Warning)
			.buttons(MessageDialogButtons::OkCancelCustom("Yes".into(), "No".into()));
		// Without a parent macOS shows it from a system process, detached from us and still there after we quit.
		if let Some(window) = app.state::<Windows>().focused().and_then(|label| app.get_webview_window(&label)) {
			dialog = dialog.parent(&window);
		}
		dialog.show(move |yes| {
			if yes {
				crate::services::open_files::open_urls(&app, &[file]);
			}
		});
	}
}

/// Sends the waiting URLs if the workbench has connected. Runs after each new URL and each `vscode_hello`.
pub fn flush(app: &AppHandle) {
	let urls = app.state::<Urls>().take(app.state::<Windows>().connected());
	if urls.is_empty() {
		return;
	}
	let app = app.clone();
	tauri::async_runtime::spawn(async move { deliver(&urls, |url| call_handler(&app, handle_url_args(url)), RETRY_DELAY).await });
}

/// `urlHandler.handleURL(...)` on the window; false if there is no window, the workbench says no,
/// or it does not answer within 5 s.
fn call_handler(app: &AppHandle, args: Json) -> impl Future<Output = bool> + use<> {
	let call = app.state::<Windows>().focused_server().map(|server| server.call("urlHandler", "handleURL", Value::from_json(args)));
	async move {
		match call {
			Some(call) => match tokio::time::timeout(Duration::from_secs(5), call).await {
				Ok(r) => r.ok().and_then(|v| v.into_json().as_bool()).unwrap_or(false),
				Err(_) => false,
			},
			None => false,
		}
	}
}

/// The `url` channel the workbench calls to open one of our own URLs (`URLService.open` -> main's
/// `URLService.open`), which upstream routes back to a window's `handleURL`.
pub struct Channel(pub AppHandle);

impl ServerChannel for Channel {
	fn call(&self, _ctx: &str, command: &str, arg: Value) -> BoxFuture<'static, Result<Value, CallError>> {
		match command {
			// arg is `[uri, options]`, already the `handleURL` argument list.
			"open" => {
				let handled = call_handler(&self.0, arg.into_json());
				async move { Ok(Value::Object(Json::Bool(handled.await))) }.boxed()
			}
			_ => futures::future::ready(Err(CallError::not_implemented("url", command))).boxed(),
		}
	}
}

#[cfg(test)]
mod tests {
	#[test]
	fn confirm_message_hides_control_chars() {
		let m = super::confirm_open_message(std::path::Path::new("/a\nb\u{7}c"), "T");
		assert!(m.contains("'/a?b?c'"));
	}

	use super::*;

	#[test]
	fn confirm_open_message_names_workspaces() {
		let ws = confirm_open_message(Path::new("/x/a.code-workspace"), "P");
		assert!(ws.starts_with("An external application wants to open '/x/a.code-workspace' in P. Do you want to open this workspace file?"), "{ws}");
		assert!(confirm_open_message(Path::new("/x/repo"), "P").contains("open this file or folder?"));
	}

	#[test]
	fn converts_url_to_uri_components() {
		let url = Url::parse("tenacity://open/a%20b?x=1&y=%26#frag").unwrap();
		let args = handle_url_args(&url);
		assert_eq!(args[0], json!({ "$mid": 1, "scheme": "tenacity", "authority": "open", "path": "/a b", "query": "x=1&y=&", "fragment": "frag" }));
		assert_eq!(args[1], json!({ "originalUrl": "tenacity://open/a%20b?x=1&y=%26#frag" }));
		let bare = uri_components(&Url::parse("tenacity://open?x=1").unwrap());
		assert_eq!((bare["authority"].as_str(), bare["path"].as_str(), bare["query"].as_str()), (Some("open"), Some(""), Some("x=1")));
	}

	/// The hosts `call` was asked for, in order; `handled(host, nth call)` answers.
	async fn delivered(urls: &[Url], handled: impl Fn(&str, usize) -> bool) -> Vec<String> {
		let calls = Mutex::new(Vec::new());
		let call = |url: &Url| {
			let mut calls = calls.lock().unwrap();
			calls.push(url.host_str().unwrap().to_owned());
			std::future::ready(handled(url.host_str().unwrap(), calls.len()))
		};
		deliver(urls, call, Duration::ZERO).await;
		calls.into_inner().unwrap()
	}

	#[tokio::test]
	async fn urls_that_arrive_before_the_window_are_delivered_once_and_in_order() {
		let urls = Urls::default();
		for url in ["tenacity://a", "tenacity://b"] {
			urls.0.lock().unwrap().push(url.parse().unwrap());
			assert!(urls.take(false).is_empty(), "no workbench yet: keep it");
		}
		assert_eq!(delivered(&urls.take(true), |_, _| true).await, ["a", "b"]);
		assert!(urls.take(true).is_empty());
	}

	#[tokio::test]
	async fn retries_a_refused_url_without_holding_up_the_others() {
		let urls = ["tenacity://a", "tenacity://b", "tenacity://c"].map(|u| u.parse().unwrap());
		// `b` is refused once (workbench not ready), then accepted.
		assert_eq!(delivered(&urls, |host, nth| host != "b" || nth > 3).await, ["a", "b", "c", "b"]);
	}

	#[tokio::test]
	async fn gives_up_after_the_retry_limit() {
		let calls = delivered(&["tenacity://a".parse().unwrap()], |_, _| false).await;
		assert_eq!(calls.len(), RETRIES as usize + 1);
	}

	#[test]
	fn maps_file_links_to_file_urls() {
		assert_eq!(file_url("file", "/Users/a b/x.rs").unwrap().as_str(), "file:///Users/a%20b/x.rs");
		assert!(file_url("open", "/x").is_none());
		assert!(file_url("file", "").is_none());
		assert!(file_url("file", "relative").is_none());
	}
}
