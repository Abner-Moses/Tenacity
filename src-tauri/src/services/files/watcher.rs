//! The file watcher of the `localFilesystem` channel (`watch`, `unwatch`, the `fileChange` event).
//! Upstream's main process refuses recursive watches because it has a separate watcher process;
//! `notify` makes them cheap here. Watches do what that process does: collect 75 ms, filter
//! `excludes`, coalesce.

use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::{Duration, Instant};

use futures::channel::mpsc::{UnboundedSender, unbounded};
use futures::stream::StreamExt;
use notify::{EventKind, RecursiveMode, Watcher};
use serde_json::{Value as Json, json};
use vscode_ipc::{CallError, EventStream, Value};

use super::{arg_json, arg_path};

#[derive(Default)]
pub struct Watchers {
	/// `fileChange` listeners by session id.
	sessions: Mutex<HashMap<String, UnboundedSender<Value>>>,
	/// Running watchers by session id + request id.
	running: Mutex<HashMap<(String, String), notify::RecommendedWatcher>>,
}

impl Watchers {
	/// `fileChange(sessionId)`: the changes of every watch of this session.
	pub fn listen(&self, args: &[Value]) -> EventStream {
		let (sender, receiver) = unbounded();
		self.sessions.lock().unwrap().insert(arg_json(args, 0).as_str().unwrap_or_default().to_owned(), sender);
		receiver.boxed()
	}

	/// `watch(sessionId, req, resource, opts)`: a no-op when the session has no `fileChange`
	/// listener, like upstream. Events are collected for `WATCH_DELAY`, filtered and coalesced.
	/// shortcut: no `ThrottledWorker` chunking (upstream sends 500 changes per 200 ms at most);
	/// add it if a huge change burst floods the renderer.
	pub fn watch(&self, args: &[Value]) -> Result<(), CallError> {
		let session = arg_json(args, 0).as_str().unwrap_or_default().to_owned();
		let Some(sender) = self.sessions.lock().unwrap().get(&session).cloned() else { return Ok(()) };
		let path = arg_path(args, 2)?;
		let opts = arg_json(args, 3);
		let correlation = opts["correlationId"].clone();
		let recursive = opts["recursive"] == true;
		let excludes = parse_excludes(&path, &opts["excludes"]);
		// A missing path is watched through its nearest existing ancestor (recursively); `root`
		// stays the requested path so only events at or under it pass.
		let watch_path = path.ancestors().find(|p| p.exists()).unwrap_or(&path).to_path_buf();
		let recursive_watch = recursive || watch_path != path;
		let (raw_sender, raw) = std::sync::mpsc::channel::<Result<Vec<(PathBuf, i32)>, String>>();
		let root = path.clone();
		let sender_err = sender.clone();
		// Ends when the watcher (and with it `raw_sender`) is dropped by `unwatch`.
		std::thread::spawn(move || {
			while let Ok(first) = raw.recv() {
				let mut batch = Vec::new();
				let mut errors = Vec::new();
				let deadline = Instant::now() + WATCH_DELAY;
				let mut next = Some(first);
				while let Some(item) = next {
					match item {
						Ok(changes) => batch.extend(changes),
						Err(error) => errors.push(error),
					}
					next = raw.recv_timeout(deadline.saturating_duration_since(Instant::now())).ok();
				}
				batch.retain(|(path, _)| !is_filtered(path, &root, recursive, &excludes));
				let changes: Vec<Json> = coalesce(batch)
					.into_iter()
					.map(|(path, kind)| {
						let mut change = json!({ "resource": crate::window_config::file_uri(&path), "type": kind });
						if !correlation.is_null() {
							change["cId"] = correlation.clone();
						}
						change
					})
					.collect();
				if !changes.is_empty() && sender.unbounded_send(Value::from_json(Json::Array(changes))).is_err() {
					return;
				}
				for error in errors {
					let _ = sender.unbounded_send(Value::String(error));
				}
			}
		});
		let watcher = notify::recommended_watcher(move |event: notify::Result<notify::Event>| {
			let _ = raw_sender.send(match event {
				Ok(event) => Ok(event.paths.iter().filter_map(|path| Some((path.clone(), change_type(&event.kind, path)?))).collect()),
				Err(error) => Err(error.to_string()),
			});
		});
		// Upstream reports watch failures as a string event on the session stream, not as an error.
		let mut watcher = match watcher {
			Ok(watcher) => watcher,
			Err(e) => {
				let _ = sender_err.unbounded_send(Value::String(e.to_string()));
				return Ok(());
			}
		};
		let mode = if recursive_watch { RecursiveMode::Recursive } else { RecursiveMode::NonRecursive };
		if let Err(e) = watcher.watch(&watch_path, mode) {
			let _ = sender_err.unbounded_send(Value::String(e.to_string()));
			return Ok(());
		}
		self.running.lock().unwrap().insert(watch_key(args), watcher);
		Ok(())
	}

	pub fn unwatch(&self, args: &[Value]) {
		self.running.lock().unwrap().remove(&watch_key(args));
	}
}

/// Session id and request id; a tuple so "s1"+"12" can never equal "s11"+"2".
fn watch_key(args: &[Value]) -> (String, String) {
	(arg_json(args, 0).as_str().unwrap_or_default().to_owned(), arg_json(args, 1).to_string())
}

/// notify event → upstream `FileChangeType` (UPDATED = 0, ADDED = 1, DELETED = 2).
fn change_type(kind: &EventKind, path: &Path) -> Option<i32> {
	match kind {
		EventKind::Access(_) => None,
		// FSEvents merges flags (created+removed): a file that is gone now is a delete, whatever
		// kind notify reported, otherwise coalescing would cancel Create+Remove.
		_ if fs::symlink_metadata(path).is_err() => Some(2), // a dangling link still exists
		EventKind::Create(_) => Some(1),
		EventKind::Modify(notify::event::ModifyKind::Data(_) | notify::event::ModifyKind::Metadata(_)) => Some(0),
		// Renames and unknown kinds: the path is there now.
		_ => Some(1),
	}
}

/// Upstream `FILE_CHANGES_HANDLER_DELAY`: events are collected this long, then coalesced and sent.
const WATCH_DELAY: Duration = Duration::from_millis(75);

/// Upstream `parseWatcherPatterns`: a pattern that is neither absolute nor starts with `**` is
/// relative to the watched folder. Invalid patterns are dropped.
/// shortcut: `{a,b}` brace patterns are not supported by the glob crate, and `includes` is ignored
/// (upstream default is empty; the extension host filters again). Upgrade if either is needed.
fn parse_excludes(root: &Path, excludes: &Json) -> Vec<glob::Pattern> {
	let root = glob::Pattern::escape(&root.to_string_lossy());
	excludes
		.as_array()
		.into_iter()
		.flatten()
		.filter_map(Json::as_str)
		.filter_map(|p| glob::Pattern::new(&if p.starts_with("**") || p.starts_with('/') { p.to_owned() } else { format!("{}/{p}", root.trim_end_matches('/')) }).ok())
		.collect()
}

const EXCLUDE_MATCH: glob::MatchOptions = glob::MatchOptions { case_sensitive: false, require_literal_separator: true, require_literal_leading_dot: false };

/// Upstream `isFiltered` plus the non-recursive subtree filter (FSEvents reports the whole subtree).
fn is_filtered(path: &Path, root: &Path, recursive: bool, excludes: &[glob::Pattern]) -> bool {
	!path.starts_with(root) || (!recursive && path != root && path.parent() != Some(root)) || excludes.iter().any(|p| p.matches_path_with(path, EXCLUDE_MATCH))
}

/// Upstream `coalesceEvents`: ADDED then DELETED cancels, DELETED then ADDED is UPDATED, ADDED then
/// UPDATED stays ADDED, otherwise the latest type wins. Keys ignore case (macOS); a rename that
/// only changes case keeps both events.
fn coalesce(changes: Vec<(PathBuf, i32)>) -> Vec<(PathBuf, i32)> {
	let mut out: Vec<Option<(PathBuf, i32)>> = Vec::new();
	let mut by_key: HashMap<String, usize> = HashMap::new();
	for (path, kind) in changes {
		let key = path.to_string_lossy().to_lowercase();
		let Some(&index) = by_key.get(&key) else {
			by_key.insert(key, out.len());
			out.push(Some((path, kind)));
			continue;
		};
		let (existing_path, existing) = out[index].as_mut().unwrap();
		if *existing_path != path && (kind == 1 || kind == 2) {
			by_key.insert(key, out.len());
			out.push(Some((path, kind)));
		} else if *existing == 1 && kind == 2 {
			out[index] = None;
			by_key.remove(&key);
		} else if *existing == 2 && kind == 1 {
			*existing = 0;
		} else if !(*existing == 1 && kind == 0) {
			*existing = kind;
		}
	}
	// Upstream's second step: a DELETE under an also-deleted folder is redundant. Paths sort by component,
	// so everything under a folder comes right after it (`a`, `a/b`, `a-b`).
	let mut out: Vec<(PathBuf, i32)> = out.into_iter().flatten().collect();
	let mut kept: Vec<PathBuf> = out.iter().filter(|(_, k)| *k == 2).map(|(p, _)| p.clone()).collect();
	kept.sort();
	kept.dedup_by(|p, folder| p.starts_with(folder));
	out.retain(|(p, k)| *k != 2 || kept.binary_search(p).is_ok());
	out
}

#[cfg(test)]
mod tests {
	use vscode_ipc::ServerChannel;

	use super::super::Channel;
	use super::super::tests::{call, temp_dir, uri};
	use super::*;

	fn start_watch(c: &Channel, dir: &Path, opts: Json) -> EventStream {
		let events = c.listen("w", "fileChange", Value::Array(vec![Value::String("s1".into())])).unwrap();
		call(c, "watch", vec![Value::String("s1".into()), Value::String("r1".into()), uri(dir), Value::Object(opts)]).unwrap();
		std::thread::sleep(Duration::from_millis(300)); // FSEvents needs a moment to start
		events
	}

	/// Every `(file name, type)` reported within `ms`.
	fn collect(events: &mut EventStream, ms: u64) -> Vec<(String, i64)> {
		tauri::async_runtime::block_on(async {
			let mut seen = Vec::new();
			let deadline = tokio::time::Instant::now() + Duration::from_millis(ms);
			while let Ok(Some(Value::Array(changes))) = tokio::time::timeout_at(deadline, events.next()).await {
				for change in changes {
					let Value::Object(change) = change else { continue };
					let path = change["resource"]["path"].as_str().unwrap_or_default();
					seen.push((path.rsplit('/').next().unwrap().to_owned(), change["type"].as_i64().unwrap()));
				}
			}
			seen
		})
	}

	#[test]
	fn watch_reports_added_modified_deleted_files() {
		let dir = temp_dir();
		let c = Channel::default();
		let mut events = start_watch(&c, &dir, json!({ "recursive": false, "excludes": [] }));
		fs::write(dir.join("new.txt"), "x").unwrap();
		let seen = collect(&mut events, 1500);
		assert!(seen.iter().any(|(n, t)| n == "new.txt" && (*t == 1 || *t == 0)), "{seen:?}");
		assert_eq!(seen.iter().filter(|(n, _)| n == "new.txt").count(), 1, "coalesced: {seen:?}");

		fs::write(dir.join("new.txt"), "changed").unwrap();
		let seen = collect(&mut events, 1500);
		assert!(seen.contains(&("new.txt".into(), 0)) || seen.contains(&("new.txt".into(), 1)), "{seen:?}");

		fs::remove_file(dir.join("new.txt")).unwrap();
		let seen = collect(&mut events, 1500);
		assert!(seen.contains(&("new.txt".into(), 2)), "{seen:?}");

		call(&c, "unwatch", vec![Value::String("s1".into()), Value::String("r1".into())]).unwrap();
		assert!(c.watchers.running.lock().unwrap().is_empty());
		fs::write(dir.join("after.txt"), "x").unwrap();
		assert!(collect(&mut events, 700).is_empty());
		fs::remove_dir_all(dir).unwrap();
	}

	#[test]
	fn watching_a_missing_path_reports_it_when_created() {
		let dir = temp_dir();
		let c = Channel::default();
		let mut events = start_watch(&c, &dir.join("dir/x.txt"), json!({ "recursive": false, "excludes": [] }));
		fs::create_dir(dir.join("dir")).unwrap();
		fs::write(dir.join("dir/x.txt"), "x").unwrap();
		let seen = collect(&mut events, 1500);
		assert_eq!(seen, vec![("x.txt".to_string(), 1)], "{seen:?}");
		fs::remove_dir_all(dir).unwrap();
	}

	#[test]
	fn non_recursive_ignores_grandchildren_and_excludes_drop_matches() {
		let dir = temp_dir();
		fs::create_dir(dir.join("sub")).unwrap();
		let c = Channel::default();
		let mut events = start_watch(&c, &dir, json!({ "recursive": false, "excludes": ["*.log"] }));
		fs::write(dir.join("sub/x.txt"), "x").unwrap();
		fs::write(dir.join("a.log"), "x").unwrap();
		fs::write(dir.join("b.txt"), "x").unwrap();
		let seen = collect(&mut events, 1500);
		assert!(seen.iter().any(|(n, _)| n == "b.txt"), "{seen:?}");
		assert!(!seen.iter().any(|(n, _)| n == "x.txt" || n == "a.log"), "{seen:?}");
		fs::remove_dir_all(dir).unwrap();
	}

	#[test]
	fn coalesce_follows_upstream_rules() {
		let p = |n: &str| PathBuf::from(format!("/t/{n}"));
		assert_eq!(coalesce(vec![(p("a"), 1), (p("a"), 2)]), vec![]);
		assert_eq!(coalesce(vec![(p("a"), 2), (p("a"), 1)]), vec![(p("a"), 0)]);
		assert_eq!(coalesce(vec![(p("a"), 1), (p("a"), 0)]), vec![(p("a"), 1)]);
		assert_eq!(coalesce(vec![(p("a"), 0), (p("a"), 2), (p("b"), 0)]), vec![(p("a"), 2), (p("b"), 0)]);
		assert_eq!(coalesce(vec![(p("a"), 2), (p("A"), 1)]), vec![(p("a"), 2), (p("A"), 1)]);
		// a delete under a deleted folder is dropped
		assert_eq!(coalesce(vec![(p("d/f"), 2), (p("d"), 2), (p("e"), 2)]), vec![(p("d"), 2), (p("e"), 2)]);
		// ... but not its siblings whose names start the same
		assert_eq!(coalesce(vec![(p("a-b"), 2), (p("a/b"), 2), (p("a.c"), 2), (p("a"), 2), (p("a/b/c"), 2)]), vec![(p("a-b"), 2), (p("a.c"), 2), (p("a"), 2)]);
		assert_eq!(coalesce(vec![(p("a/b"), 2), (p("a-b"), 2)]), vec![(p("a/b"), 2), (p("a-b"), 2)]);
	}

	#[test]
	fn excludes_are_relative_to_the_watched_folder() {
		let root = Path::new("/w");
		let ex = parse_excludes(root, &json!(["node_modules/**", "**/.git/**"]));
		assert!(is_filtered(Path::new("/w/node_modules/x/y.js"), root, true, &ex));
		assert!(is_filtered(Path::new("/w/a/.git/HEAD"), root, true, &ex));
		assert!(!is_filtered(Path::new("/w/src/a.rs"), root, true, &ex));
		assert!(is_filtered(Path::new("/w/src/a.rs"), root, false, &[]));
	}
}
