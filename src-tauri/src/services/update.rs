//! `update` channel. Port of `UpdateChannel` (`platform/update/common/updateIpc.ts`) on
//! `tauri-plugin-updater`: the state machine of `platform/update/common/update.ts` (`State`) serialized
//! as the client expects. Configured by product.json `updateUrl` (manifest URL, https) and
//! `updatePublicKey` (the base64 minisign public key the plugin expects); either empty = Disabled.
//! The renderer never reaches the plugin (no updater permission in `capabilities/`): only this channel does.
// shortcut: macOS archive updates only (`UpdateType.Archive`); no automatic check on startup or polling
// (upstream polls and honours `update.mode`): only "Check for Updates…" checks. `isLatestVersion` is
// derived from the state, not a new request. The current version is tauri.conf.json `version` (= package.json's).

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

use futures::future::{BoxFuture, FutureExt};
use futures::stream::StreamExt;
use serde_json::{Value as Json, json};
use tauri::{AppHandle, Manager, Runtime, Url};
use tauri_plugin_updater::{Update, Updater, UpdaterExt};
use tokio::sync::broadcast;
use vscode_ipc::{CallError, EventStream, ServerChannel, Value};

// `StateType` / `DisablementReason` / `UpdateType` values in update.ts.
const NOT_BUILT: i64 = 0;
const MISSING_CONFIGURATION: i64 = 4;
const INVALID_CONFIGURATION: i64 = 5;
const ARCHIVE: i64 = 1;

struct Inner {
	app: AppHandle,
	config: Option<(Url, String)>,
	state: Mutex<Json>,
	pending: Mutex<Option<Update>>,
	events: broadcast::Sender<Json>,
	checked: AtomicBool,
}

#[derive(Clone)]
pub struct Channel(Arc<Inner>);

fn disabled(reason: i64) -> Json {
	json!({ "type": "disabled", "reason": reason })
}

fn idle(error: Option<String>, not_available: bool) -> Json {
	json!({ "type": "idle", "updateType": ARCHIVE, "error": error, "notAvailable": not_available.then_some(true) })
}

fn iupdate(update: &Update) -> Json {
	json!({ "version": update.version, "productVersion": update.version, "url": update.download_url })
}

/// The updater for one manifest URL, verifying with `pubkey`. Only https URLs reach it from the app.
fn updater<R: Runtime>(app: &impl Manager<R>, url: Url, pubkey: &str) -> tauri_plugin_updater::Result<Updater> {
	app.updater_builder().pubkey(pubkey).endpoints(vec![url])?.build()
}

/// The manifest URL and key from product.json, with the state they imply.
fn configure(product: &Json, dev: bool) -> (Option<(Url, String)>, Json) {
	if dev {
		return (None, disabled(NOT_BUILT));
	}
	let text = |key: &str| product[key].as_str().unwrap_or_default().trim().to_owned();
	let (url, key) = (text("updateUrl"), text("updatePublicKey"));
	if url.is_empty() || key.is_empty() {
		return (None, disabled(MISSING_CONFIGURATION));
	}
	match Url::parse(&url) {
		Ok(url) if url.scheme() == "https" => (Some((url, key)), idle(None, false)),
		_ => (None, disabled(INVALID_CONFIGURATION)),
	}
}

impl Channel {
	pub fn new(app: AppHandle, product: &Json) -> Self {
		let (config, state) = configure(product, crate::window_config::DEV);
		Self(Arc::new(Inner { app, config, state: Mutex::new(state), pending: Mutex::new(None), events: broadcast::channel(16).0, checked: AtomicBool::new(false) }))
	}
}

impl Inner {
	fn set(&self, state: Json) {
		*self.state.lock().unwrap() = state.clone();
		let _ = self.events.send(state);
	}

	/// Sets `next` only if the state's type is `from`, under one lock; false when another caller got there first.
	fn transition(&self, from: &str, next: Json) -> bool {
		let mut state = self.state.lock().unwrap();
		if state["type"] != from {
			return false;
		}
		*state = next.clone();
		let _ = self.events.send(next);
		true
	}

	async fn check(&self, explicit: bool) {
		let Some((url, key)) = &self.config else { return };
		if !self.transition("idle", json!({ "type": "checking for updates", "explicit": explicit })) {
			return;
		}
		let result = match updater(&self.app, url.clone(), key) {
			Ok(updater) => updater.check().await,
			Err(e) => Err(e),
		};
		self.checked.store(result.is_ok(), Ordering::Relaxed);
		match result {
			Ok(Some(update)) => {
				self.set(json!({ "type": "available for download", "update": iupdate(&update) }));
				*self.pending.lock().unwrap() = Some(update);
			}
			Ok(None) => self.set(idle(None, explicit)),
			Err(e) => self.set(idle(Some(e.to_string()), false)),
		}
	}

	/// Downloads (the plugin verifies the signature) and installs the pending update in place.
	async fn download(&self, explicit: bool) {
		let Some(update) = self.pending.lock().unwrap().take() else { return };
		let info = iupdate(&update);
		let progress = |downloaded: u64, total: Option<u64>| {
			self.set(json!({ "type": "downloading", "update": info, "explicit": explicit, "overwrite": false, "downloadedBytes": downloaded, "totalBytes": total }));
		};
		if !self.transition("available for download", json!({ "type": "downloading", "update": info, "explicit": explicit, "overwrite": false, "downloadedBytes": 0, "totalBytes": null })) {
			return;
		}
		let (mut downloaded, mut percent) = (0u64, 0u64);
		let bytes = update.download(|chunk, total| {
			downloaded += chunk as u64;
			// Only a changed whole percent is worth an event to every window.
			let now = total.filter(|t| *t > 0).map_or(0, |t| downloaded * 100 / t);
			if now != percent {
				percent = now;
				progress(downloaded, total);
			}
		}, || {}).await;
		match bytes.and_then(|bytes| update.install(bytes)) {
			Ok(()) => self.set(json!({ "type": "ready", "update": info, "explicit": explicit, "overwrite": false })),
			Err(e) => self.set(idle(Some(e.to_string()), false)),
		}
	}

	fn latest(&self) -> Value {
		let state = self.state.lock().unwrap();
		match state["type"].as_str().unwrap_or_default() {
			// Only after a check completed: a fresh idle (no check yet) carries no answer.
			"idle" if state["error"].is_null() && self.checked.load(Ordering::Relaxed) => Value::from_json(json!(true)),
			"available for download" | "downloading" | "ready" => Value::from_json(json!(false)),
			_ => Value::Undefined,
		}
	}
}

impl ServerChannel for Channel {
	fn call(&self, _ctx: &str, command: &str, arg: Value) -> BoxFuture<'static, Result<Value, CallError>> {
		let inner = self.0.clone();
		let command = command.to_owned();
		let explicit = arg.into_json().as_bool().unwrap_or(false);
		async move {
			match command.as_str() {
				"checkForUpdates" => inner.check(explicit).await,
				"downloadUpdate" => inner.download(explicit).await,
				"quitAndInstall" => {
					let windows = inner.app.state::<crate::ipc::Windows>();
					let folder = windows.labels().first().and_then(|label| windows.folder(label));
					super::native_host::relaunch(&inner.app, folder);
				}
				"_getInitialState" => return Ok(Value::from_json(inner.state.lock().unwrap().clone())),
				"isLatestVersion" => return Ok(inner.latest()),
				// macOS installs during the download (no separate apply step), like upstream's darwin service.
				"applyUpdate" | "_applySpecificUpdate" | "setInternalOrg" | "setEarlyStagingDefault" => {}
				_ => return Err(CallError::message(format!("Call not found: {command}"))),
			}
			Ok(Value::Undefined)
		}
		.boxed()
	}

	fn listen(&self, _ctx: &str, event: &str, _arg: Value) -> Result<EventStream, CallError> {
		match event {
			"onStateChange" => Ok(futures::stream::unfold(self.0.events.subscribe(), |mut rx| async move {
				loop {
					match rx.recv().await {
						Ok(state) => return Some((Value::from_json(state), rx)),
						Err(broadcast::error::RecvError::Lagged(_)) => continue,
						Err(broadcast::error::RecvError::Closed) => return None,
					}
				}
			})
			.boxed()),
			_ => Err(CallError::message(format!("Event not found: {event}"))),
		}
	}
}

#[cfg(test)]
mod tests {
	use std::io::{Cursor, Read, Write};
	use std::net::TcpListener;

	use base64::Engine;
	use base64::engine::general_purpose::STANDARD;

	use super::*;

	/// A minisign keypair made now: (public key as product.json `updatePublicKey`, secret key).
	fn keypair() -> (String, minisign::SecretKey) {
		let pair = minisign::KeyPair::generate_unencrypted_keypair().unwrap();
		(STANDARD.encode(pair.pk.to_box().unwrap().to_string()), pair.sk)
	}

	fn sign(sk: &minisign::SecretKey, data: &[u8], version: &str) -> String {
		let comment = format!("version:{version}");
		STANDARD.encode(minisign::sign(None, sk, Cursor::new(data), Some(&comment), None).unwrap().to_string())
	}

	/// Serves `/manifest.json` (pointing at `/app.tar.gz`) and `archive` on 127.0.0.1; returns the manifest URL.
	fn serve(archive: Vec<u8>, signature: String) -> Url {
		let listener = TcpListener::bind("127.0.0.1:0").unwrap();
		let port = listener.local_addr().unwrap().port();
		let target = tauri_plugin_updater::target().unwrap();
		let manifest = json!({ "version": "999.0.0", "platforms": { target: { "url": format!("http://127.0.0.1:{port}/app.tar.gz"), "signature": signature } } }).to_string();
		std::thread::spawn(move || {
			for mut stream in listener.incoming().flatten() {
				let mut buf = [0u8; 2048];
				let n = stream.read(&mut buf).unwrap_or(0);
				let body = if String::from_utf8_lossy(&buf[..n]).starts_with("GET /manifest.json") { manifest.clone().into_bytes() } else { archive.clone() };
				let _ = write!(stream, "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n", body.len());
				let _ = stream.write_all(&body);
			}
		});
		Url::parse(&format!("http://127.0.0.1:{port}/manifest.json")).unwrap()
	}

	/// Plugin check + download against the local server (http is allowed only here, in a debug test build).
	async fn fetch(archive: &[u8], signed: &[u8], signed_version: &str, sign_key: &minisign::SecretKey, verify_key: &str) -> tauri_plugin_updater::Result<Vec<u8>> {
		let mut context = tauri::test::mock_context(tauri::test::noop_assets());
		context.config_mut().plugins.0.insert("updater".into(), json!({ "pubkey": "", "requireSignedVersion": true }));
		let app = tauri::test::mock_builder().plugin(tauri_plugin_updater::Builder::new().build()).build(context).unwrap();
		let url = serve(archive.to_vec(), sign(sign_key, signed, signed_version));
		let update = updater(app.handle(), url, verify_key)?.check().await?.expect("manifest version is newer");
		update.download(|_, _| {}, || {}).await
	}

	#[tokio::test(flavor = "multi_thread")]
	async fn accepts_a_correctly_signed_archive() {
		let (public, secret) = keypair();
		let archive = b"dummy update archive";
		assert_eq!(fetch(archive, archive, "999.0.0", &secret, &public).await.unwrap(), archive);
	}

	#[tokio::test(flavor = "multi_thread")]
	async fn rejects_a_tampered_archive() {
		let (public, secret) = keypair();
		let err = fetch(b"tampered archive", b"dummy update archive", "999.0.0", &secret, &public).await.unwrap_err();
		assert!(matches!(err, tauri_plugin_updater::Error::Minisign(_)), "{err}");
	}

	#[tokio::test(flavor = "multi_thread")]
	async fn rejects_a_signature_from_another_key() {
		let (_, secret) = keypair();
		let (other_public, _) = keypair();
		let archive = b"dummy update archive";
		let err = fetch(archive, archive, "999.0.0", &secret, &other_public).await.unwrap_err();
		assert!(matches!(err, tauri_plugin_updater::Error::Minisign(_)), "{err}");
	}

	#[tokio::test(flavor = "multi_thread")]
	async fn rejects_a_manifest_version_that_is_not_the_signed_one() {
		let (public, secret) = keypair();
		let archive = b"dummy update archive";
		// Replay: a validly signed old release announced as 999.0.0.
		let err = fetch(archive, archive, "1.0.0", &secret, &public).await.unwrap_err();
		assert!(matches!(err, tauri_plugin_updater::Error::SignedVersionMismatch { .. }), "{err}");
	}

	#[test]
	fn missing_or_invalid_configuration_is_disabled() {
		let state = |product: Json| configure(&product, false).1;
		assert_eq!(state(json!({})), disabled(MISSING_CONFIGURATION));
		assert_eq!(state(json!({ "updateUrl": "https://x.test/m.json" })), disabled(MISSING_CONFIGURATION));
		assert_eq!(state(json!({ "updateUrl": "http://x.test/m.json", "updatePublicKey": "k" })), disabled(INVALID_CONFIGURATION));
		assert_eq!(state(json!({ "updateUrl": "https://x.test/m.json", "updatePublicKey": "k" }))["type"], "idle");
		let product = json!({ "updateUrl": "https://x.test/m.json", "updatePublicKey": "k" });
		assert_eq!(configure(&product, true).1, disabled(NOT_BUILT));
	}
}
