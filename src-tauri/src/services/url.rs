//! `tenacity://` URLs (upstream `ElectronURLListener` + the `url` channel in `app.ts`).
//! macOS hands the URL over as `RunEvent::Opened`; main passes it to the workbench's `urlHandler`
//! channel (`URLHandlerChannel.handleURL`), retrying while the workbench is not listening yet.
// shortcut: macOS only (RunEvent::Opened); one window, so the `windowId=` routing of upstream's
// `URLHandlerRouter` is skipped and every URL goes to the single window.

use std::collections::VecDeque;
use std::future::Future;
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use futures::future::{BoxFuture, FutureExt};
use percent_encoding::percent_decode_str;
use serde_json::{Value as Json, json};
use tauri::{AppHandle, Manager, Url};
use vscode_ipc::{CallError, ServerChannel, Value};

use crate::ipc::{Renderer, Servers};

/// Upstream gives up after 10 retries, 500 ms apart.
const RETRIES: u32 = 10;
const RETRY_DELAY: Duration = Duration::from_millis(500);

#[derive(Default)]
pub struct Urls {
	queue: Mutex<VecDeque<Url>>,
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
	/// Sends every queued URL through `call` (true = handled); unhandled ones are retried after `delay`.
	async fn drain<F, Fut>(&self, call: F, retries: u32, delay: Duration)
	where
		F: Fn(Url) -> Fut,
		Fut: Future<Output = bool>,
	{
		if self.flushing.swap(true, Ordering::AcqRel) {
			return; // another flush is running; it will pick up the new URLs
		}
		for attempt in 0..=retries {
			let batch: Vec<Url> = self.queue.lock().unwrap().drain(..).collect();
			let mut unhandled = Vec::new();
			for url in batch {
				if !call(url.clone()).await {
					unhandled.push(url);
				}
			}
			if unhandled.is_empty() && self.queue.lock().unwrap().is_empty() {
				break;
			}
			// Unhandled URLs go back in front of any that arrived meanwhile.
			let give_up = {
				let mut queue = self.queue.lock().unwrap();
				for url in unhandled.into_iter().rev() {
					queue.push_front(url);
				}
				let give_up = attempt == retries;
				if give_up {
					queue.clear();
				}
				give_up
			};
			if give_up {
				eprintln!("Tenacity: giving up on tenacity:// URLs after {retries} retries");
				break;
			}
			tokio::time::sleep(delay).await;
		}
		self.flushing.store(false, Ordering::Release);
	}
}

/// Queues `urls` and sends them if the workbench has connected (else `vscode_hello` flushes).
pub fn handle(app: &AppHandle, urls: impl IntoIterator<Item = Url>) {
	app.state::<Urls>().queue.lock().unwrap().extend(urls);
	flush(app);
}

pub fn flush(app: &AppHandle) {
	if !app.state::<Renderer>().connected() {
		return;
	}
	let app = app.clone();
	tauri::async_runtime::spawn(async move {
		let urls = app.state::<Urls>();
		urls.drain(|url| call_handler(&app, handle_url_args(&url)), RETRIES, RETRY_DELAY).await;
	});
}

/// `urlHandler.handleURL(...)` on the window; false if there is no window or the workbench says no.
fn call_handler(app: &AppHandle, args: Json) -> impl Future<Output = bool> + use<> {
	let call = app.state::<Servers>().get("main").map(|server| server.call("urlHandler", "handleURL", Value::from_json(args)));
	async move {
		match call {
			Some(call) => call.await.ok().and_then(|v| v.into_json().as_bool()).unwrap_or(false),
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
	use super::*;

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
		urls.queue.lock().unwrap().extend(["tenacity://a", "tenacity://b", "tenacity://c"].map(|u| Url::parse(u).unwrap()));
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
		urls.queue.lock().unwrap().push_back(Url::parse("tenacity://a").unwrap());
		let count = Mutex::new(0);
		urls.drain(|_| { *count.lock().unwrap() += 1; async { false } }, 2, Duration::ZERO).await;
		assert_eq!(*count.lock().unwrap(), 3);
		assert!(urls.queue.lock().unwrap().is_empty());
	}
}
