//! Quit / close / reload veto: upstream's `lifecycleMainService` unload handshake. Before a window
//! goes away, its workbench is asked (`vscode:onBeforeUnload`, it may veto), then told
//! (`vscode:onWillUnload`) to flush; its answers come back as `vscode:ok|cancel|reply<token>`.

use std::collections::{HashMap, HashSet};
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::time::Duration;

use futures::channel::oneshot;
use serde_json::json;
use tauri::{AppHandle, Manager};

use crate::windows::Windows;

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
	/// Token -> (window label, reply sender).
	pending: Mutex<HashMap<u64, (String, oneshot::Sender<bool>)>>,
	next_token: AtomicU64,
	/// Windows whose workbench agreed: their next `CloseRequested` goes through.
	allow_close: Mutex<HashSet<String>>,
	/// Set when exiting is decided (or forced): `ExitRequested` goes through.
	exiting: AtomicBool,
	/// Windows in a running veto round; a second round touching any of them (Cmd+Q, close click) is ignored.
	busy: Mutex<HashSet<String>>,
	/// Windows whose page called `notifyReady` (upstream `window.isReady`); a loading or broken page can't answer a veto.
	ready: Mutex<HashSet<String>>,
}

#[derive(Debug, PartialEq)]
enum Begin {
	Immediately,
	Busy,
	/// Ask these windows, in this order.
	Ask(Vec<String>),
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
		if let Some((token, answer)) = parse_reply(channel)
			&& let Some((_, tx)) = self.pending.lock().unwrap().remove(&token)
		{
			let _ = tx.send(answer);
		}
	}

	/// Registers a reply wait for `label`; `None` when it is not ready. The check and the insert share the
	/// `ready` lock, so a `reset` either runs first (None) or drops this wait afterwards.
	fn expect(&self, label: &str) -> Option<(u64, oneshot::Receiver<bool>)> {
		let ready = self.ready.lock().unwrap();
		if !ready.contains(label) {
			return None;
		}
		let token = self.next_token.fetch_add(1, Ordering::SeqCst);
		let (tx, rx) = oneshot::channel();
		self.pending.lock().unwrap().insert(token, (label.to_owned(), tx));
		Some((token, rx))
	}

	pub fn is_exiting(&self) -> bool {
		self.exiting.load(Ordering::SeqCst)
	}

	pub fn set_ready(&self, label: &str, ready: bool) {
		let mut set = self.ready.lock().unwrap();
		if ready {
			set.insert(label.to_owned());
		} else {
			set.remove(label);
		}
	}

	/// Window `label` loaded a new page or went away: it is not ready, and replies owed by its old page
	/// will never come. Dropping those senders makes `ask_all` see a veto, so `start` clears `busy`. Other windows are untouched.
	pub fn reset(&self, label: &str) {
		self.set_ready(label, false);
		self.pending.lock().unwrap().retain(|_, (l, _)| l != label);
		self.allow_close.lock().unwrap().remove(label);
	}

	/// Which of `candidates` to ask: only the ready ones; none means go ahead without asking.
	fn begin(&self, candidates: Vec<String>) -> Begin {
		let ready = self.ready.lock().unwrap();
		let ask: Vec<_> = candidates.into_iter().filter(|l| ready.contains(l)).collect();
		if ask.is_empty() {
			Begin::Immediately
		} else {
			let mut busy = self.busy.lock().unwrap();
			if ask.iter().any(|l| busy.contains(l)) {
				return Begin::Busy;
			}
			busy.extend(ask.iter().cloned());
			Begin::Ask(ask)
		}
	}
}

/// Lets the next `ExitRequested` through (also for `nativeHost.exit`, which upstream never vetoes).
pub fn allow_exit(app: &AppHandle) {
	save_session(app);
	app.state::<Lifecycle>().exiting.store(true, Ordering::SeqCst);
}

/// Remembers the open windows, except while exiting closes them one by one. After the last window
/// closes, its folder stays remembered, like upstream's `lastClosedState`.
pub fn save_session(app: &AppHandle) {
	if !app.state::<Lifecycle>().is_exiting()
		&& let Some(folders) = app.state::<Windows>().session()
	{
		app.state::<crate::window_config::Main>().save_session(&folders);
	}
}

/// Upstream `lifecycleMainService` unload: `onBeforeUnload` to each window in turn (any veto stops
/// everything), then `onWillUnload` to each, then `then`. `target` is the one window being unloaded;
/// `None` (quit) asks every window.
pub fn start(app: &AppHandle, reason: Reason, target: Option<String>, then: impl FnOnce(&AppHandle) + Send + 'static) {
	let candidates = target.map_or_else(|| app.state::<Windows>().labels(), |label| vec![label]);
	let labels = match app.state::<Lifecycle>().begin(candidates) {
		Begin::Immediately => return then(app),
		Begin::Busy => return,
		Begin::Ask(labels) => labels,
	};
	let app = app.clone();
	tauri::async_runtime::spawn(async move {
		let lifecycle = app.state::<Lifecycle>();
		let windows = app.state::<Windows>();
		let agreed = ask_all(&lifecycle, &labels, reason, |label, msg| windows.send_to(label, &msg)).await;
		if agreed {
			then(&app);
		}
		lifecycle.busy.lock().unwrap().retain(|l| !labels.contains(l));
	});
}

/// Both phases over `labels`; true when nobody vetoed. A window that is no longer ready (destroyed or
/// reloading since the round began) is skipped as "no veto", like upstream `doUnload`.
async fn ask_all(lifecycle: &Lifecycle, labels: &[String], reason: Reason, send: impl Fn(&str, serde_json::Value)) -> bool {
	for label in labels {
		let Some((token, rx)) = lifecycle.expect(label) else { continue };
		send(label, json!({ "channel": "vscode:onBeforeUnload", "args": [{ "okChannel": format!("vscode:ok{token}"), "cancelChannel": format!("vscode:cancel{token}"), "reason": reason as u8 }] }));
		// No timeout here, like upstream: the workbench may be showing a dialog.
		// A dropped reply (the window reset mid-ask) counts as a veto.
		if !rx.await.unwrap_or(false) {
			return false;
		}
	}
	for label in labels {
		let Some((token, rx)) = lifecycle.expect(label) else { continue };
		send(label, json!({ "channel": "vscode:onWillUnload", "args": [{ "replyChannel": format!("vscode:reply{token}"), "reason": reason as u8 }] }));
		// shortcut: 5 s cap per window on onWillUnload so a hung renderer can't block quitting; upstream waits forever.
		// A renderer that is gone (crashed page) must not keep the app from closing.
		let _ = tokio::time::timeout(Duration::from_secs(5), rx).await;
	}
	true
}

/// Reloads the window's page; the new page is not ready until it calls `notifyReady`.
pub fn reload_window(app: &AppHandle, label: &str) {
	app.state::<Lifecycle>().set_ready(label, false);
	if let Some(window) = app.get_webview_window(label) {
		let _ = window.reload();
	}
}

/// Quits through the lifecycle veto (unsaved files can cancel it), then starts a new process, which reopens the windows.
pub fn relaunch(app: &AppHandle) {
	start(app, Reason::Quit, None, |app| {
		// Before the new process reads the saved windows.
		allow_exit(app);
		// Not `app.restart()`: it reuses the startup argv (reopens the startup folder) and the new
		// process can claim the socket before this one exits. Free the socket, then spawn.
		let main = app.state::<crate::window_config::Main>();
		let _ = std::fs::remove_file(main.user_data_dir.join("tenacity.sock"));
		if let Ok(exe) = std::env::current_exe()
			&& let Err(e) = std::process::Command::new(exe).spawn()
		{
			eprintln!("tenacity: relaunch failed: {e}");
		}
		app.exit(0)
	});
}

/// From `on_window_event`: veto the close and ask that window's workbench, unless it already agreed.
pub fn on_close_requested(app: &AppHandle, label: &str, api: &tauri::CloseRequestApi) {
	if app.state::<Lifecycle>().allow_close.lock().unwrap().remove(label) {
		return;
	}
	api.prevent_close();
	let label = label.to_owned();
	start(app, Reason::Close, Some(label.clone()), move |app| {
		app.state::<Lifecycle>().allow_close.lock().unwrap().insert(label.clone());
		if let Some(window) = app.get_webview_window(&label) {
			let _ = window.close();
		}
	});
}

/// From `RunEvent::ExitRequested`: Cmd+Q, `app.exit` (`code` set) and the last window closing (`code` None) land here.
pub fn on_exit_requested(app: &AppHandle, code: Option<i32>, api: &tauri::ExitRequestApi) {
	if app.state::<Lifecycle>().is_exiting() {
		return;
	}
	if app.webview_windows().is_empty() {
		// shortcut: macOS only, closing the last window keeps the app running; a Dock click reopens one (RunEvent::Reopen).
		if code.is_none() {
			api.prevent_exit();
		}
		return;
	}
	api.prevent_exit();
	start(app, Reason::Quit, None, |app| {
		allow_exit(app);
		app.exit(0);
	});
}

#[cfg(test)]
mod tests {
	use super::*;

	fn labels(l: &[&str]) -> Vec<String> {
		l.iter().map(|s| s.to_string()).collect()
	}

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
		assert_eq!(lifecycle.begin(labels(&["w1"])), Begin::Immediately);
		assert!(lifecycle.busy.lock().unwrap().is_empty());
		lifecycle.set_ready("w1", true);
		assert_eq!(lifecycle.begin(labels(&["w1"])), Begin::Ask(labels(&["w1"])));
		assert_eq!(lifecycle.begin(labels(&["w1"])), Begin::Busy);
	}

	#[test]
	fn quit_asks_every_ready_window_in_order() {
		let lifecycle = Lifecycle::default();
		lifecycle.set_ready("w1", true);
		lifecycle.set_ready("w3", true);
		assert_eq!(lifecycle.begin(labels(&["w1", "w2", "w3"])), Begin::Ask(labels(&["w1", "w3"])));
		lifecycle.busy.lock().unwrap().clear();
		// Closing a not-ready window asks nobody, even while other windows are ready.
		assert_eq!(lifecycle.begin(labels(&["w2"])), Begin::Immediately);
	}

	#[test]
	fn resolve_answers_once_and_ignores_unknown() {
		let lifecycle = Lifecycle::default();
		lifecycle.resolve("vscode:ok99");
		lifecycle.set_ready("w1", true);
		let (token, mut rx) = lifecycle.expect("w1").unwrap();
		lifecycle.resolve(&format!("vscode:cancel{token}"));
		lifecycle.resolve(&format!("vscode:ok{token}"));
		assert_eq!(rx.try_recv(), Ok(Some(false)));
	}

	#[test]
	fn reset_cancels_only_that_windows_wait() {
		let lifecycle = Lifecycle::default();
		lifecycle.set_ready("w1", true);
		lifecycle.set_ready("w2", true);
		let (t1, mut rx1) = lifecycle.expect("w1").unwrap();
		let (_, rx2) = lifecycle.expect("w2").unwrap();
		lifecycle.reset("w2");
		// Same handling as `start`: a dropped reply counts as a veto.
		assert!(!futures::executor::block_on(rx2).unwrap_or(false));
		assert!(!lifecycle.ready.lock().unwrap().contains("w2"));
		assert!(lifecycle.ready.lock().unwrap().contains("w1"));
		lifecycle.resolve(&format!("vscode:ok{t1}"));
		assert_eq!(rx1.try_recv(), Ok(Some(true)));
	}

	#[test]
	fn window_gone_before_it_is_asked_does_not_hang_the_round() {
		let lifecycle = Lifecycle::default();
		lifecycle.set_ready("1", true);
		lifecycle.set_ready("2", true);
		let ask = match lifecycle.begin(labels(&["1", "2"])) {
			Begin::Ask(a) => a,
			_ => panic!("expected Ask"),
		};
		let rt = tokio::runtime::Builder::new_current_thread().enable_time().build().unwrap();
		let agreed = rt.block_on(ask_all(&lifecycle, &ask, Reason::Quit, |label, msg| {
			let token = lifecycle.pending.lock().unwrap().keys().copied().next().unwrap();
			if msg["channel"] == "vscode:onBeforeUnload" && label == "1" {
				// Window 2 goes away while window 1 shows its prompt; window 1 then agrees.
				lifecycle.reset("2");
				lifecycle.resolve(&format!("vscode:ok{token}"));
			} else {
				lifecycle.resolve(&format!("vscode:reply{token}"));
			}
		}));
		assert!(agreed);
		lifecycle.busy.lock().unwrap().retain(|l| !ask.contains(l));
		assert!(lifecycle.busy.lock().unwrap().is_empty());
	}

	#[test]
	fn expect_after_reset_registers_nothing() {
		let lifecycle = Lifecycle::default();
		lifecycle.set_ready("w1", true);
		lifecycle.reset("w1");
		assert!(lifecycle.expect("w1").is_none());
		assert!(lifecycle.pending.lock().unwrap().is_empty());
	}

	#[test]
	fn busy_is_per_window() {
		let lifecycle = Lifecycle::default();
		lifecycle.set_ready("1", true);
		lifecycle.set_ready("2", true);
		assert_eq!(lifecycle.begin(labels(&["1"])), Begin::Ask(labels(&["1"])));
		assert_eq!(lifecycle.begin(labels(&["2"])), Begin::Ask(labels(&["2"])));
		assert_eq!(lifecycle.begin(labels(&["1"])), Begin::Busy);
		assert_eq!(lifecycle.begin(labels(&["1", "2"])), Begin::Busy);
	}
}
