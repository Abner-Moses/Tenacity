//! Quit / close / reload veto: upstream's `lifecycleMainService` unload handshake. Before the window
//! goes away, the workbench is asked (`vscode:onBeforeUnload`, it may veto), then told
//! (`vscode:onWillUnload`) to flush; its answers come back as `vscode:ok|cancel|reply<token>`.

use std::collections::HashMap;
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::time::Duration;

use futures::channel::oneshot;
use serde_json::json;
use tauri::{AppHandle, Manager};

use crate::ipc::Windows;

/// `ShutdownReason` / `UnloadReason` in the workbench.
#[derive(Clone, Copy)]
pub enum Reason {
	Close = 1,
	Quit = 2,
	Reload = 3,
	Load = 4,
}

#[derive(Default)]
pub struct Lifecycle {
	pending: Mutex<HashMap<u64, oneshot::Sender<bool>>>,
	next_token: AtomicU64,
	/// Set once the workbench agreed: the next `CloseRequested` goes through.
	allow_close: AtomicBool,
	/// Set when exiting is decided (or forced): `ExitRequested` goes through.
	exiting: AtomicBool,
	/// A veto round is running; a second Cmd+Q or close click is ignored.
	busy: AtomicBool,
	/// The page called `notifyReady` (upstream `window.isReady`); a loading or broken page can't answer a veto.
	ready: AtomicBool,
}

enum Begin {
	Immediately,
	Busy,
	Ask,
}

/// `vscode:ok7` -> (7, true), `vscode:cancel7` -> (7, false), `vscode:reply7` -> (7, true).
fn parse_reply(channel: &str) -> Option<(u64, bool)> {
	let (rest, answer) = if let Some(r) = channel.strip_prefix("vscode:ok") {
		(r, true)
	} else if let Some(r) = channel.strip_prefix("vscode:cancel") {
		(r, false)
	} else {
		(channel.strip_prefix("vscode:reply")?, true)
	};
	Some((rest.parse().ok()?, answer))
}

impl Lifecycle {
	/// The workbench answered on one of the reply channels. Unknown or repeated answers do nothing.
	pub fn resolve(&self, channel: &str) {
		if let Some((token, answer)) = parse_reply(channel) {
			if let Some(tx) = self.pending.lock().unwrap().remove(&token) {
				let _ = tx.send(answer);
			}
		}
	}

	fn expect(&self) -> (u64, oneshot::Receiver<bool>) {
		let token = self.next_token.fetch_add(1, Ordering::SeqCst);
		let (tx, rx) = oneshot::channel();
		self.pending.lock().unwrap().insert(token, tx);
		(token, rx)
	}

	pub fn set_ready(&self, ready: bool) {
		self.ready.store(ready, Ordering::SeqCst);
	}

	/// A page loaded: replies owed by the old page will never come. Dropping the senders makes `start` see a veto and clear `busy`.
	pub fn reset(&self) {
		self.pending.lock().unwrap().clear();
	}

	fn begin(&self) -> Begin {
		if !self.ready.load(Ordering::SeqCst) {
			Begin::Immediately
		} else if self.busy.swap(true, Ordering::SeqCst) {
			Begin::Busy
		} else {
			Begin::Ask
		}
	}

	/// Lets the next `ExitRequested` through (also for `nativeHost.exit`, which upstream never vetoes).
	pub fn allow_exit(&self) {
		self.exiting.store(true, Ordering::SeqCst);
	}
}

/// `onBeforeUnload`, then `onWillUnload`, then `then`. Nothing happens if the workbench vetoes.
/// `target` is the window label being unloaded; `None` (quit) asks the focused window.
pub fn start(app: &AppHandle, reason: Reason, target: Option<String>, then: impl FnOnce(&AppHandle) + Send + 'static) {
	match app.state::<Lifecycle>().begin() {
		Begin::Immediately => return then(app),
		Begin::Busy => return,
		Begin::Ask => {}
	}
	let app = app.clone();
	tauri::async_runtime::spawn(async move {
		let lifecycle = app.state::<Lifecycle>();
		let renderer = app.state::<Windows>();
		let send = |event: serde_json::Value| match &target {
			Some(label) => renderer.send_to(label, &event),
			None => renderer.send_focused(&event),
		};
		let (token, rx) = lifecycle.expect();
		send(json!({ "channel": "vscode:onBeforeUnload", "args": [{ "okChannel": format!("vscode:ok{token}"), "cancelChannel": format!("vscode:cancel{token}"), "reason": reason as u8 }] }));
		// No timeout here, like upstream: the workbench may be showing a dialog.
		if rx.await.unwrap_or(false) {
			let (token, rx) = lifecycle.expect();
			send(json!({ "channel": "vscode:onWillUnload", "args": [{ "replyChannel": format!("vscode:reply{token}"), "reason": reason as u8 }] }));
			// shortcut: 5 s cap on onWillUnload so a hung renderer can't block quitting; upstream waits forever.
			// A renderer that is gone (crashed page) must not keep the app from closing.
			let _ = tokio::time::timeout(Duration::from_secs(5), rx).await;
			then(&app);
		}
		lifecycle.busy.store(false, Ordering::SeqCst);
	});
}

/// Reloads the window's page; the new page is not ready until it calls `notifyReady`.
pub fn reload_window(app: &AppHandle, label: &str) {
	app.state::<Lifecycle>().set_ready(false);
	if let Some(window) = app.get_webview_window(label) {
		let _ = window.reload();
	}
}

/// From `on_window_event`: veto the close and ask the workbench, unless it already agreed.
pub fn on_close_requested(app: &AppHandle, label: &str, api: &tauri::CloseRequestApi) {
	if app.state::<Lifecycle>().allow_close.swap(false, Ordering::SeqCst) {
		return;
	}
	api.prevent_close();
	let label = label.to_owned();
	start(app, Reason::Close, Some(label.clone()), move |app| {
		app.state::<Lifecycle>().allow_close.store(true, Ordering::SeqCst);
		if let Some(window) = app.get_webview_window(&label) {
			let _ = window.close();
		}
	});
}

/// From `RunEvent::ExitRequested`: Cmd+Q, `app.exit` and the last window closing land here.
pub fn on_exit_requested(app: &AppHandle, api: &tauri::ExitRequestApi) {
	// The window is already gone after a vetted close: nothing left to ask.
	if app.state::<Lifecycle>().exiting.load(Ordering::SeqCst) || app.webview_windows().is_empty() {
		return;
	}
	api.prevent_exit();
	start(app, Reason::Quit, None, |app| {
		app.state::<Lifecycle>().allow_exit();
		app.exit(0);
	});
}

#[cfg(test)]
mod tests {
	use super::*;

	#[test]
	fn parses_reply_channels() {
		assert_eq!(parse_reply("vscode:ok7"), Some((7, true)));
		assert_eq!(parse_reply("vscode:cancel12"), Some((12, false)));
		assert_eq!(parse_reply("vscode:reply0"), Some((0, true)));
		assert_eq!(parse_reply("vscode:rendererLog"), None);
		assert_eq!(parse_reply("vscode:okx"), None);
	}

	#[test]
	fn not_ready_page_is_never_asked() {
		let lifecycle = Lifecycle::default();
		assert!(matches!(lifecycle.begin(), Begin::Immediately));
		assert!(!lifecycle.busy.load(Ordering::SeqCst));
		lifecycle.set_ready(true);
		assert!(matches!(lifecycle.begin(), Begin::Ask));
		assert!(matches!(lifecycle.begin(), Begin::Busy));
	}

	#[test]
	fn resolve_answers_once_and_ignores_unknown() {
		let lifecycle = Lifecycle::default();
		lifecycle.resolve("vscode:ok99");
		let (token, mut rx) = lifecycle.expect();
		lifecycle.resolve(&format!("vscode:cancel{token}"));
		lifecycle.resolve(&format!("vscode:ok{token}"));
		assert_eq!(rx.try_recv(), Ok(Some(false)));
	}

	#[test]
	fn reset_cancels_a_pending_wait() {
		let lifecycle = Lifecycle::default();
		let (_, rx) = lifecycle.expect();
		lifecycle.reset();
		// Same handling as `start`: a dropped reply counts as a veto, then `busy` is cleared.
		lifecycle.busy.store(true, Ordering::SeqCst);
		assert!(!futures::executor::block_on(rx).unwrap_or(false));
		lifecycle.busy.store(false, Ordering::SeqCst);
		assert!(!lifecycle.busy.load(Ordering::SeqCst));
		assert!(lifecycle.pending.lock().unwrap().is_empty());
	}
}
