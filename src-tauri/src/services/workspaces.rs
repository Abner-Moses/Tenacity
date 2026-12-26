//! `workspaces` channel, recently-opened part. Port of `WorkspacesMainService` +
//! `WorkspacesHistoryMainService` (`platform/workspaces/electron-main/`).
//!
//! The list lives in application *shared* storage under `history.recentlyOpenedPathsList`, as
//! upstream's `toStoreData` JSON (`{ entries: [{ folderUri | workspace: { id, configPath } | fileUri,
//! label?, remoteAuthority? }] }`, URIs as `URI#toString()` strings), so existing data stays valid.
//! Entries stay in that stored shape in memory; only the wire form (`UriComponents`) is converted.
//!
//! The client is `ProxyChannel.toService(channel, { context: windowId })`: arguments are `[windowId, ...args]`.
//!
//! Differences from upstream, on purpose:
//! - No macOS dock / recent-documents update, no Windows jump list, no agent-sessions workspace
//!   canonicalization (stripped).
//! - `clearRecentlyOpened` ignores `confirm` (the renderer client never sends it).
//! - Other commands (`enterWorkspace`, `createUntitledWorkspace`, ...) are `NotImplemented` until the tracer asks.

use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use futures::channel::mpsc::{UnboundedSender, unbounded};
use futures::future::{BoxFuture, FutureExt};
use futures::stream::StreamExt;
use percent_encoding::{AsciiSet, NON_ALPHANUMERIC, percent_decode_str, utf8_percent_encode};
use serde_json::{Value as Json, json};
use vscode_ipc::{CallError, EventStream, ServerChannel, Value};

use super::storage;

const KEY: &str = "history.recentlyOpenedPathsList";
const MAX_TOTAL_RECENT_ENTRIES: usize = 500;
const COMMON_FILES_FILTER: [&str; 3] = ["COMMIT_EDITMSG", "MERGE_MSG", "git-rebase-todo"];

/// Shared with the `call` futures, which run SQLite I/O off the main thread.
pub struct Channel(Arc<Inner>);

pub struct Inner {
	storage: Arc<storage::Channel>,
	/// `<userData>/Workspaces`: untitled workspaces are never added to the list.
	untitled_home: PathBuf,
	// shortcut: the change event reaches only this window (one Channel per `vscode_hello`, W35); share one Channel in app state with 3.12.
	listeners: Mutex<Vec<UnboundedSender<Value>>>,
	/// Serializes load -> modify -> save, so the window-start `add_recent` and a renderer add can't lose an entry.
	lock: Mutex<()>,
}

impl std::ops::Deref for Channel {
	type Target = Inner;
	fn deref(&self) -> &Inner {
		&self.0
	}
}

impl Channel {
	pub fn new(storage: Arc<storage::Channel>, user_data_dir: &Path) -> Self {
		Self(Arc::new(Inner { storage, untitled_home: user_data_dir.join("Workspaces"), listeners: Mutex::default(), lock: Mutex::default() }))
	}
}

impl Inner {

	fn load(&self) -> Result<Vec<Json>, CallError> {
		let raw = self.storage.handle("getValue", json!({ "key": KEY, "applicationShared": true }))?;
		// Like upstream: unparsable or missing data is an empty list.
		let stored = raw.as_str().and_then(|s| serde_json::from_str::<Json>(s).ok());
		Ok(stored.and_then(|s| s["entries"].as_array().cloned()).unwrap_or_default())
	}

	fn save(&self, entries: Vec<Json>) -> Result<(), CallError> {
		let value = json!({ "entries": entries }).to_string();
		self.storage.handle("updateItems", json!({ "applicationShared": true, "insert": [[KEY, value]] }))?;
		self.listeners.lock().unwrap().retain(|tx| tx.unbounded_send(Value::Undefined).is_ok());
		Ok(())
	}

	/// Main-process add (upstream `windowsMainService` calls `addRecentlyOpened` for each opened path).
	pub fn add_recent(&self, recent: Json) -> Result<(), CallError> {
		self.handle("addRecentlyOpened", json!([1, [recent]])).map(drop)
	}

	fn handle(&self, command: &str, args: Json) -> Result<Json, CallError> {
		let _guard = self.lock.lock().unwrap_or_else(|e| e.into_inner());
		Ok(match command {
			"getRecentlyOpened" => to_wire(&self.load()?),
			"addRecentlyOpened" => {
				let incoming = args[1].as_array().into_iter().flatten().map(from_wire).collect::<Vec<_>>();
				self.save(add(self.load()?, incoming, &self.untitled_home))?;
				Json::Null
			}
			"removeRecentlyOpened" => {
				let remove: Vec<String> = args[1].as_array().into_iter().flatten().map(|u| key(&uri_to_string(u))).collect();
				let before = self.load()?;
				let kept: Vec<Json> = before.iter().filter(|e| !remove.contains(&key(&location(e)))).cloned().collect();
				if kept.len() != before.len() {
					self.save(kept)?;
				}
				Json::Null
			}
			"clearRecentlyOpened" => {
				self.save(vec![])?;
				Json::Null
			}
			// shortcut: the backup service (hot exit) isn't ported, so there are never dirty workspaces;
			// the "Open Recent" picker calls this. Port with `IBackupMainService`.
			"getDirtyWorkspaces" => json!([]),
			_ => return Err(CallError::not_implemented("workspaces", command)),
		})
	}
}

impl ServerChannel for Channel {
	fn call(&self, _ctx: &str, command: &str, arg: Value) -> BoxFuture<'static, Result<Value, CallError>> {
		// shortcut: each call is its own spawn_blocking and the Mutex is not FIFO, so un-awaited calls (add then remove) may apply out of order; use one worker queue if the workbench ever relies on it.
		let (inner, command) = (self.0.clone(), command.to_owned());
		async move {
			tauri::async_runtime::spawn_blocking(move || inner.handle(&command, arg.into_json()).map(Value::from_json))
				.await
				.map_err(|e| CallError::message(e.to_string()))?
		}
		.boxed()
	}

	fn listen(&self, _ctx: &str, event: &str, _arg: Value) -> Result<EventStream, CallError> {
		match event {
			"onDidChangeRecentlyOpened" => {
				let (tx, rx) = unbounded();
				self.listeners.lock().unwrap().push(tx);
				Ok(rx.boxed())
			}
			_ => Err(CallError::message(format!("Event not found: {event}"))),
		}
	}
}

// ---- list logic (`addRecentlyOpened` / `mergeEntriesFromStorage`) ----

fn is_workspace_entry(e: &Json) -> bool {
	e.get("folderUri").is_some() || e.get("workspace").is_some()
}

/// `location()`: the URI string an entry is identified by.
fn location(e: &Json) -> String {
	e["folderUri"].as_str().or(e["workspace"]["configPath"].as_str()).or(e["fileUri"].as_str()).unwrap_or_default().to_owned()
}

/// `extUriBiasedIgnorePathCase.getComparisonKey`: path case is ignored (macOS file system, and all non-file schemes).
fn key(uri: &str) -> String {
	uri.to_lowercase()
}

fn add(existing: Vec<Json>, incoming: Vec<Json>, untitled_home: &Path) -> Vec<Json> {
	// Entries to add, minus duplicates, untitled workspaces and git's common scratch files.
	let mut fresh: Vec<Json> = vec![];
	for e in incoming {
		let seen = |same: &dyn Fn(&Json) -> bool| fresh.iter().any(same);
		let keep = if e.get("workspace").is_some() {
			let config = parse_uri(&location(&e));
			let untitled = Path::new(config["path"].as_str().unwrap_or_default()).starts_with(untitled_home);
			!untitled && !seen(&|o| o["workspace"]["id"] == e["workspace"]["id"])
		} else if e.get("folderUri").is_some() {
			!seen(&|o| o.get("folderUri").is_some() && key(&location(o)) == key(&location(&e)))
		} else {
			let uri = parse_uri(&location(&e));
			let name = uri["path"].as_str().unwrap_or_default().rsplit('/').next().unwrap_or_default().to_owned();
			let filtered = uri["scheme"] == "file" && COMMON_FILES_FILTER.contains(&name.as_str());
			!filtered && !seen(&|o| o.get("fileUri").is_some() && key(&location(o)) == key(&location(&e)))
		};
		if keep {
			fresh.push(e);
		}
	}

	// Merge: new entries first, then stored ones not already present; a stored label fills a missing one.
	let (mut workspaces, mut files) = (vec![], vec![]);
	for e in fresh.into_iter().chain(existing) {
		let list: &mut Vec<Json> = if is_workspace_entry(&e) { &mut workspaces } else { &mut files };
		match list.iter_mut().find(|o| key(&location(o)) == key(&location(&e))) {
			Some(o) => {
				if o["label"].is_null() && e["label"].is_string() {
					o["label"] = e["label"].clone();
				}
			}
			None => list.push(e),
		}
	}
	workspaces.truncate(MAX_TOTAL_RECENT_ENTRIES);
	files.truncate(MAX_TOTAL_RECENT_ENTRIES);
	workspaces.extend(files);
	workspaces
}

// ---- wire <-> stored ----

/// `IRecent` with `UriComponents` -> stored entry (`toStoreData`).
fn from_wire(r: &Json) -> Json {
	let (uri, mut e) = if r.get("workspace").is_some() {
		let config = &r["workspace"]["configPath"];
		(config, json!({ "workspace": { "id": r["workspace"]["id"], "configPath": uri_to_string(config) } }))
	} else if r.get("folderUri").is_some() {
		(&r["folderUri"], json!({ "folderUri": uri_to_string(&r["folderUri"]) }))
	} else {
		(&r["fileUri"], json!({ "fileUri": uri_to_string(&r["fileUri"]) }))
	};
	// Only store the label if it differs from the path (so the UI can render the path better).
	if let Some(label) = r["label"].as_str().filter(|l| Some(*l) != uri["path"].as_str()) {
		e["label"] = label.into();
	}
	if r["remoteAuthority"].is_string() {
		e["remoteAuthority"] = r["remoteAuthority"].clone();
	}
	e
}

/// Stored entries -> `IRecentlyOpened` (`restoreRecentlyOpened`); unrecognised entries are skipped.
fn to_wire(entries: &[Json]) -> Json {
	let (mut workspaces, mut files) = (vec![], vec![]);
	for e in entries {
		let mut out = serde_json::Map::new();
		let list = if let Some(f) = e["folderUri"].as_str() {
			out.insert("folderUri".into(), parse_uri(f));
			&mut workspaces
		} else if let (Some(id), Some(c)) = (e["workspace"]["id"].as_str(), e["workspace"]["configPath"].as_str()) {
			out.insert("workspace".into(), json!({ "id": id, "configPath": parse_uri(c) }));
			&mut workspaces
		} else if let Some(f) = e["fileUri"].as_str() {
			out.insert("fileUri".into(), parse_uri(f));
			&mut files
		} else {
			continue;
		};
		for k in ["label", "remoteAuthority"] {
			if e[k].is_string() {
				out.insert(k.into(), e[k].clone());
			}
		}
		list.push(Json::Object(out));
	}
	json!({ "workspaces": workspaces, "files": files })
}

// shortcut: minimal `URI#toString` / `URI.parse` (no Windows drive letters, no `%` edge cases beyond
// percent-coding); upgrade with Windows or remote support.
const COMPONENT: &AsciiSet = &NON_ALPHANUMERIC.remove(b'-').remove(b'.').remove(b'_').remove(b'~');
const PATH: &AsciiSet = &COMPONENT.remove(b'/');
const AUTHORITY: &AsciiSet = &COMPONENT.remove(b'@').remove(b':');

fn uri_to_string(u: &Json) -> String {
	let scheme = u["scheme"].as_str().unwrap_or("file");
	let authority = u["authority"].as_str().unwrap_or_default();
	let enc = |s: &str, set: &'static AsciiSet| utf8_percent_encode(s, set).to_string();
	let mut s = format!("{scheme}:");
	if !authority.is_empty() || scheme == "file" {
		s += &format!("//{}", enc(authority, AUTHORITY));
	}
	s += &enc(u["path"].as_str().unwrap_or_default(), PATH);
	if let Some(q) = u["query"].as_str().filter(|q| !q.is_empty()) {
		s += &format!("?{}", enc(q, COMPONENT));
	}
	if let Some(f) = u["fragment"].as_str().filter(|f| !f.is_empty()) {
		s += &format!("#{}", enc(f, COMPONENT));
	}
	s
}

fn parse_uri(s: &str) -> Json {
	let dec = |s: &str| percent_decode_str(s).decode_utf8_lossy().into_owned();
	let (rest, fragment) = s.split_once('#').unwrap_or((s, ""));
	let (rest, query) = rest.split_once('?').unwrap_or((rest, ""));
	let (scheme, rest) = rest.split_once(':').unwrap_or(("file", rest));
	let (authority, mut path) = match rest.strip_prefix("//") {
		Some(r) => r.split_at(r.find('/').unwrap_or(r.len())),
		None => ("", rest),
	};
	let path_owned;
	if !path.starts_with('/') && matches!(scheme, "file" | "http" | "https") {
		path_owned = format!("/{path}");
		path = &path_owned;
	}
	let mut u = json!({ "$mid": 1, "scheme": scheme, "path": dec(path) });
	for (k, v) in [("authority", authority), ("query", query), ("fragment", fragment)] {
		if !v.is_empty() {
			u[k] = dec(v).into();
		}
	}
	u
}

#[cfg(test)]
mod tests {
	use super::*;

	fn folder(p: &str) -> Json {
		json!({ "folderUri": { "$mid": 1, "scheme": "file", "path": p } })
	}
	fn file(p: &str) -> Json {
		json!({ "fileUri": { "$mid": 1, "scheme": "file", "path": p } })
	}
	fn paths(channel: &Channel, field: &str, list: &str) -> Vec<String> {
		let all = channel.handle("getRecentlyOpened", json!([1])).unwrap();
		all[list].as_array().unwrap().iter().map(|e| e[field]["path"].as_str().unwrap().to_owned()).collect()
	}

	#[test]
	fn main_adds_an_opened_folder() {
		let dir = std::env::temp_dir().join(format!("tenacity-workspaces-{}", uuid::Uuid::new_v4()));
		let storage = Arc::new(storage::Channel::new(&dir.join("data"), &dir.join("shared")));
		let channel = Channel::new(storage, &dir.join("data"));
		channel.add_recent(crate::window_config::recent(Path::new("/tmp/proj"))).unwrap();
		assert_eq!(channel.load().unwrap(), [json!({ "folderUri": "file:///tmp/proj" })]);
		assert_eq!(paths(&channel, "folderUri", "workspaces"), ["/tmp/proj"]);
		let _ = std::fs::remove_dir_all(dir);
	}

	#[test]
	fn recents_add_dedupe_limit_remove_clear() {
		let dir = std::env::temp_dir().join(format!("tenacity-workspaces-{}", uuid::Uuid::new_v4()));
		let storage = Arc::new(storage::Channel::new(&dir.join("data"), &dir.join("shared")));
		let channel = Channel::new(storage, &dir.join("data"));
		let mut events = channel.listen("w", "onDidChangeRecentlyOpened", Value::Undefined).ok().unwrap();
		let call = |c: &str, a: Json| channel.handle(c, a).unwrap();

		call("addRecentlyOpened", json!([1, [folder("/a"), folder("/b"), folder("/A"), file("/a/COMMIT_EDITMSG"), file("/f/x y.txt")]]));
		// Duplicates (also case-insensitively) collapse; common files are filtered; new entries go first.
		assert_eq!(paths(&channel, "folderUri", "workspaces"), ["/a", "/b"]);
		assert_eq!(paths(&channel, "fileUri", "files"), ["/f/x y.txt"]);

		// Re-adding moves to the front and keeps one copy; stored data uses `URI#toString()` strings.
		call("addRecentlyOpened", json!([1, [folder("/b")]]));
		assert_eq!(paths(&channel, "folderUri", "workspaces"), ["/b", "/a"]);
		let stored = channel.load().unwrap();
		assert_eq!(stored[0], json!({ "folderUri": "file:///b" }));
		assert_eq!(stored[2], json!({ "fileUri": "file:///f/x%20y.txt" }));

		// Untitled workspaces are skipped.
		let untitled = json!({ "workspace": { "id": "1", "configPath": { "scheme": "file", "path": format!("{}/Workspaces/1/w.code-workspace", dir.join("data").display()) } } });
		call("addRecentlyOpened", json!([1, [untitled]]));
		assert_eq!(channel.load().unwrap().len(), 3);

		// Limit: 500 per kind, newest kept.
		let many: Vec<Json> = (0..510).map(|i| folder(&format!("/m{i}"))).collect();
		call("addRecentlyOpened", json!([1, many]));
		let ws = paths(&channel, "folderUri", "workspaces");
		assert_eq!((ws.len(), ws[0].as_str(), ws[499].as_str()), (500, "/m0", "/m499"));
		assert_eq!(paths(&channel, "fileUri", "files").len(), 1);

		call("removeRecentlyOpened", json!([1, [{ "scheme": "file", "path": "/M0" }, { "scheme": "file", "path": "/f/x y.txt" }]]));
		assert_eq!(paths(&channel, "folderUri", "workspaces")[0], "/m1");
		assert!(paths(&channel, "fileUri", "files").is_empty());

		call("clearRecentlyOpened", json!([1]));
		assert!(channel.load().unwrap().is_empty());
		assert_eq!(call("getDirtyWorkspaces", json!([1])), json!([]));
		assert!(channel.handle("enterWorkspace", json!([1])).is_err());

		// One event per saved change: 4 adds, 1 remove, 1 clear.
		let mut n = 0;
		while events.next().now_or_never().flatten().is_some() {
			n += 1;
		}
		assert_eq!(n, 6);
		let _ = std::fs::remove_dir_all(dir);
	}
}
