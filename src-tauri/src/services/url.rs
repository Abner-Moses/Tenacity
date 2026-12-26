//! `tenacity://` URLs (upstream `ElectronURLListener` + the `url` channel in `app.ts`).
//! macOS hands the URL over as `RunEvent::Opened`; main passes it to the workbench's `urlHandler`
//! channel (`URLHandlerChannel.handleURL`), retrying while the workbench is not listening yet.
// shortcut: macOS only (RunEvent::Opened). Every URL goes to the focused window; the `windowId=`
// routing of upstream's `URLHandlerRouter` is not ported.

use std::collections::VecDeque;
use std::future::Future;
use std::path::Path;
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use futures::future::{BoxFuture, FutureExt};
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

#[derive(Default)]
pub struct Urls {
	queue: Mutex<VecDeque<(Url, u32)>>,
	flushing: AtomicBool,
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

impl Urls {
	/// Sends every queued URL through `call` (true = handled). An unhandled URL is retried after `delay`
	/// and dropped once it has failed `retries + 1` times (each URL has its own budget).
	async fn drain<F, Fut>(&self, call: F, retries: u32, delay: Duration)
	where
		F: Fn(Url) -> Fut,
		Fut: Future<Output = bool>,
	{
		loop {
			if self.flushing.swap(true, Ordering::AcqRel) {
				return; // another flush is running; it will pick up the new URLs
			}
			loop {
				let batch: Vec<(Url, u32)> = self.queue.lock().unwrap().drain(..).collect();
				if batch.is_empty() {
					break;
				}
				let mut unhandled = Vec::new();
				for (url, tries) in batch {
					if call(url.clone()).await {
						continue;
					}
					if tries >= retries {
						eprintln!("Tenacity: giving up on {url} after {retries} retries");
					} else {
						unhandled.push((url, tries + 1));
					}
				}
				if unhandled.is_empty() {
					continue;
				}
				// Unhandled URLs go back in front of any that arrived meanwhile.
				{
					let mut queue = self.queue.lock().unwrap();
					for item in unhandled.into_iter().rev() {
						queue.push_front(item);
					}
				}
				tokio::time::sleep(delay).await;
			}
			self.flushing.store(false, Ordering::Release);
			// A URL pushed after the last empty check but before the store above would be stranded.
			if self.queue.lock().unwrap().is_empty() {
				return;
			}
		}
	}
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
	app.state::<Urls>().queue.lock().unwrap().extend(urls.into_iter().map(|(_, u)| (u, 0)));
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

pub fn flush(app: &AppHandle) {
	if !app.state::<Windows>().connected() {
		return;
	}
	let app = app.clone();
	tauri::async_runtime::spawn(async move {
		let urls = app.state::<Urls>();
		urls.drain(|url| call_handler(&app, handle_url_args(&url)), RETRIES, RETRY_DELAY).await;
	});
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

	#[tokio::test]
	async fn flushes_in_order_and_retries_unhandled() {
		let urls = Urls::default();
		urls.queue.lock().unwrap().extend(["tenacity://a", "tenacity://b", "tenacity://c"].map(|u| (Url::parse(u).unwrap(), 0)));
		let calls = Mutex::new(Vec::new());
		let b_refused = AtomicBool::new(false);
		urls.drain(
			|url| {
				calls.lock().unwrap().push(url.host_str().unwrap().to_owned());
				// `b` is refused once (workbench not ready), then accepted.
				let handled = url.host_str() != Some("b") || b_refused.swap(true, Ordering::SeqCst);
				async move { handled }
			},
			3,
			Duration::ZERO,
		)
		.await;
		assert_eq!(*calls.lock().unwrap(), ["a", "b", "c", "b"]);
		assert!(urls.queue.lock().unwrap().is_empty());
	}

	#[tokio::test]
	async fn gives_up_after_the_retry_limit() {
		let urls = Urls::default();
		urls.queue.lock().unwrap().push_back((Url::parse("tenacity://a").unwrap(), 0));
		let count = Mutex::new(0);
		urls.drain(|_| { *count.lock().unwrap() += 1; async { false } }, 2, Duration::ZERO).await;
		assert_eq!(*count.lock().unwrap(), 3);
		assert!(urls.queue.lock().unwrap().is_empty());
	}

	#[test]
	fn gives_up_per_url_not_for_the_whole_queue() {
		let urls = Urls::default();
		urls.queue.lock().unwrap().push_back((Url::parse("tenacity://a").unwrap(), 0));
		let count = Mutex::new(0);
		let late = AtomicBool::new(false);
		// `a` always fails; `b` is pushed during the second attempt and has a fresh budget.
		let rt = tokio::runtime::Builder::new_current_thread().enable_time().build().unwrap();
		rt.block_on(urls.drain(
			|url| {
				*count.lock().unwrap() += 1;
				if !late.swap(true, Ordering::SeqCst) {
					urls.queue.lock().unwrap().push_back((Url::parse("tenacity://b").unwrap(), 0));
				}
				let ok = url.host_str() == Some("b");
				async move { ok }
			},
			2,
			Duration::ZERO,
		));
		// a: 3 failures then dropped; b: handled at its first call.
		assert_eq!(*count.lock().unwrap(), 4);
		assert!(urls.queue.lock().unwrap().is_empty());
	}

	#[tokio::test]
	async fn delivers_a_url_pushed_during_the_last_call() {
		let urls = Urls::default();
		urls.queue.lock().unwrap().push_back((Url::parse("tenacity://a").unwrap(), 0));
		let calls = Mutex::new(Vec::new());
		urls.drain(
			|url| {
				calls.lock().unwrap().push(url.host_str().unwrap().to_owned());
				if url.host_str() == Some("a") {
					urls.queue.lock().unwrap().push_back((Url::parse("tenacity://b").unwrap(), 0));
				}
				async { true }
			},
			1,
			Duration::ZERO,
		)
		.await;
		assert_eq!(*calls.lock().unwrap(), ["a", "b"]);
		assert!(!urls.flushing.load(Ordering::SeqCst));
	}

	#[test]
	fn maps_file_links_to_file_urls() {
		assert_eq!(file_url("file", "/Users/a b/x.rs").unwrap().as_str(), "file:///Users/a%20b/x.rs");
		assert!(file_url("open", "/x").is_none());
		assert!(file_url("file", "").is_none());
		assert!(file_url("file", "relative").is_none());
	}
}
