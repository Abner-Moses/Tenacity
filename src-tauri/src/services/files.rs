//! `localFilesystem` channel. Port of `DiskFileSystemProviderChannel`
//! (`platform/files/electron-main/diskFileSystemProviderServer.ts` and
//! `platform/files/node/diskFileSystemProviderServer.ts`) over `DiskFileSystemProvider`
//! (`platform/files/node/diskFileSystemProvider.ts`). The client is
//! `platform/files/common/diskFileSystemProviderClient.ts`.
//!
//! Errors carry upstream's names (`markAsFileSystemProviderError`): `<code> (FileSystemError)`,
//! e.g. `EntryNotFound (FileSystemError)`. The workbench reads the code back from the name.
//!
//! Differences from upstream, on purpose:
//! - No resource locks around atomic reads/writes and no named-pipe support.
//! - Recursive watches are served too (upstream's main process refuses them because it has a
//!   separate watcher process; `notify` makes them cheap here). Watches are what upstream's
//!   watcher utility process does: collect 75 ms, filter `excludes`, coalesce.

use std::collections::HashMap;
use std::fs::{self, File};
use std::io::{self, ErrorKind};
use std::os::unix::fs::{FileExt, PermissionsExt};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicI32, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use futures::channel::mpsc::{UnboundedSender, unbounded};
use futures::future::{BoxFuture, FutureExt, ready};
use futures::stream::StreamExt;
use notify::{EventKind, RecursiveMode, Watcher};
use serde_json::{Value as Json, json};
use vscode_ipc::{CallError, EventStream, ServerChannel, Value};

use super::file_path;

/// `FileType`
const FILE: i32 = 1;
const DIRECTORY: i32 = 2;
const SYMBOLIC_LINK: i32 = 64;

/// Open handles: the file and whether it was opened for writing (flushed on close).
type Handles = Arc<Mutex<HashMap<i32, (Arc<File>, bool)>>>;

#[derive(Default)]
pub struct Channel {
	handles: Handles,
	next_handle: Arc<AtomicI32>,
	/// `fileChange` listeners by session id.
	sessions: Arc<Mutex<HashMap<String, UnboundedSender<Value>>>>,
	/// Watchers by session id + request id.
	watchers: Mutex<HashMap<(String, String), notify::RecommendedWatcher>>,
}

/// `createFileSystemProviderError(message, code)`.
fn fs_error(code: &str, message: impl Into<String>) -> CallError {
	CallError::new(format!("{code} (FileSystemError)"), message)
}

/// `toFileSystemProviderError`: node error codes → `FileSystemProviderErrorCode`.
fn io_error(error: io::Error, path: &Path) -> CallError {
	let code = match error.kind() {
		ErrorKind::NotFound => "EntryNotFound",
		ErrorKind::IsADirectory => "EntryIsADirectory",
		ErrorKind::NotADirectory => "EntryNotADirectory",
		ErrorKind::AlreadyExists => "EntryExists",
		ErrorKind::PermissionDenied => "NoPermissions",
		_ => "Unknown",
	};
	fs_error(code, format!("{error}: '{}'", path.display()))
}

/// Upstream `FilePermission.Locked`: the owner has no write bit (`(mode & 0o200) === 0`).
fn locked(meta: &fs::Metadata) -> bool {
	meta.permissions().mode() & 0o200 == 0
}

/// `toFileSystemProviderWriteError`: a permission error on a read-only file means "write locked".
fn write_error(error: io::Error, path: &Path) -> CallError {
	let locked = error.kind() == ErrorKind::PermissionDenied && fs::metadata(path).is_ok_and(|m| locked(&m));
	if locked { fs_error("EntryWriteLocked", format!("{error}: '{}'", path.display())) } else { io_error(error, path) }
}

fn arg_path(args: &[Value], i: usize) -> Result<PathBuf, CallError> {
	file_path(&args.get(i).cloned().unwrap_or(Value::Undefined).into_json())
}

fn arg_json(args: &[Value], i: usize) -> Json {
	args.get(i).cloned().map_or(Json::Null, Value::into_json)
}

/// A JS number: small integers arrive as `Int`, others (e.g. file positions past 2 GiB) as JSON.
fn arg_u64(args: &[Value], i: usize) -> u64 {
	arg_json(args, i).as_f64().unwrap_or(0.0) as u64
}

fn arg_bytes(args: &[Value], i: usize) -> &[u8] {
	match args.get(i) {
		Some(Value::VSBuffer(b) | Value::Buffer(b)) => b,
		_ => &[],
	}
}

/// `SymlinkSupport.stat` + `DiskFileSystemProvider.stat`: follows links, flags them, and reports
/// dangling links as `Unknown | SymbolicLink`.
fn stat(path: &Path) -> io::Result<Json> {
	let lstat = fs::symlink_metadata(path)?;
	let link = lstat.file_type().is_symlink();
	let target = if link { fs::metadata(path).ok() } else { Some(lstat.clone()) };
	let meta = target.as_ref().unwrap_or(&lstat);
	let mut kind = match &target {
		Some(m) if m.is_file() => FILE,
		Some(m) if m.is_dir() => DIRECTORY,
		_ => 0,
	};
	if link {
		kind |= SYMBOLIC_LINK;
	}
	let ms = |t: io::Result<std::time::SystemTime>| t.ok().and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok()).map_or(0, |d| d.as_millis() as u64);
	let mut result = json!({
		"type": kind,
		"ctime": ms(meta.created()), // creation time, like upstream (birthtime)
		"mtime": ms(meta.modified()),
		"size": meta.len(),
	});
	// `FilePermission`: Locked = 2, Executable = 4.
	let mut permissions = 0;
	if locked(meta) {
		permissions |= 2;
	}
	if meta.permissions().mode() & 0o111 != 0 {
		permissions |= 4;
	}
	if permissions != 0 {
		result["permissions"] = permissions.into();
	}
	Ok(result)
}

fn file_type(path: &Path) -> io::Result<i32> {
	Ok(stat(path)?["type"].as_i64().unwrap_or(0) as i32)
}

// shortcut: macOS only, the file system is case-insensitive by default (upstream: `PathCaseSensitive` only on Linux).
fn same_path_ignoring_case(a: &Path, b: &Path) -> bool {
	a.to_string_lossy().to_lowercase() == b.to_string_lossy().to_lowercase()
}

/// `validateMoveCopy`: checks the source, the overwrite rules, and clears a target that can't be
/// replaced in place.
fn validate_move_copy(from: &Path, to: &Path, copy: bool, overwrite: bool, atomic: bool) -> Result<(), CallError> {
	let from_type = file_type(from).map_err(|_| fs_error("EntryNotFound", "File to move/copy does not exist"))?;
	if atomic && from_type & FILE == 0 {
		return Err(fs_error("Unavailable", "Atomic renames only support files."));
	}
	if same_path_ignoring_case(from, to) {
		return if copy { Err(fs_error("EntryExists", "File cannot be copied to same path with different path case")) } else { Ok(()) };
	}
	let Ok(to_type) = file_type(to) else { return Ok(()) };
	if atomic && to_type & FILE == 0 {
		return Err(fs_error("Unavailable", "Atomic renames only support replacing files."));
	}
	if !overwrite {
		return Err(fs_error("EntryExists", "File at target already exists and thus will not be moved/copied to unless overwrite is specified"));
	}
	if from_type & FILE != 0 && to_type & FILE != 0 {
		return Ok(());
	}
	delete(to, true).map_err(|e| io_error(e, to))
}

fn delete(path: &Path, recursive: bool) -> io::Result<()> {
	let is_dir = fs::symlink_metadata(path)?.is_dir();
	match (is_dir, recursive) {
		(true, true) => fs::remove_dir_all(path),
		(true, false) => fs::remove_dir(path),
		(false, _) => fs::remove_file(path),
	}
}

/// `Promises.copy` with `preserveSymlinks: true`.
fn copy(from: &Path, to: &Path) -> io::Result<()> {
	let meta = fs::symlink_metadata(from)?;
	if meta.file_type().is_symlink() {
		return std::os::unix::fs::symlink(fs::read_link(from)?, to);
	}
	if meta.is_dir() {
		fs::create_dir_all(to)?;
		for entry in fs::read_dir(from)? {
			let entry = entry?;
			copy(&entry.path(), &to.join(entry.file_name()))?;
		}
		return Ok(());
	}
	fs::copy(from, to).map(|_| ())
}

/// `Promises.rename`: across volumes (EXDEV) copy, then delete the source.
// shortcut: the copy keeps symlinks (upstream resolves them when crossing devices) and a symlink moved over an existing file on another volume fails EEXIST, fine for moves.
fn rename(from: &Path, to: &Path) -> io::Result<()> {
	fs::rename(from, to).or_else(|e| if e.kind() == ErrorKind::CrossesDevices { copy(from, to).and_then(|()| delete(from, true)) } else { Err(e) })
}

/// `open` for writing: `w` (truncate/create) or `a`, after `unlock` makes a read-only file writable.
fn open_for_write(path: &Path, opts: &Json) -> Result<File, CallError> {
	if opts["unlock"] == true
		&& let Ok(meta) = fs::metadata(path)
		&& locked(&meta)
	{
		let _ = fs::set_permissions(path, fs::Permissions::from_mode(meta.permissions().mode() | 0o200)); // upstream: chmod u+w
	}
	let append = opts["append"] == true;
	File::options().write(true).create(true).append(append).truncate(!append).open(path).map_err(|e| write_error(e, path))
}

fn write_file(path: &Path, content: &[u8], opts: &Json) -> Result<(), CallError> {
	use std::io::Write;
	// Atomic: write `<name><postfix>` and rename it over the target, unless the target is a link.
	if let Some(postfix) = opts["atomic"]["postfix"].as_str()
		&& !fs::symlink_metadata(path).is_ok_and(|m| m.file_type().is_symlink())
	{
		let mut temp = path.as_os_str().to_owned();
		temp.push(postfix);
		let temp = PathBuf::from(temp);
		let plain = json!({ "create": true, "overwrite": true, "unlock": opts["unlock"], "append": opts["append"] });
		write_file(&temp, content, &plain)?;
		return fs::rename(&temp, path).map_err(|e| {
			let _ = fs::remove_file(&temp);
			io_error(e, path)
		});
	}
	if opts["create"] != true || opts["overwrite"] != true {
		match (path.exists(), opts["create"] == true, opts["overwrite"] == true) {
			(true, _, false) => return Err(fs_error("EntryExists", "File already exists")),
			(false, false, _) => return Err(fs_error("EntryNotFound", "File does not exist")),
			_ => {}
		}
	}
	let mut file = open_for_write(path, opts)?;
	file.write_all(content).and_then(|()| file.sync_data()).map_err(|e| write_error(e, path))
}

/// The blocking part of `call`, run off the IPC thread.
fn run(command: &str, args: &[Value], handles: &Handles, next_handle: &AtomicI32) -> Result<Value, CallError> {
	let path = || arg_path(args, 0);
	let handle = |i| handles.lock().unwrap().get(&(arg_u64(args, i) as i32)).map(|(f, _)| f.clone()).ok_or_else(|| fs_error("Unknown", "Invalid file handle"));
	Ok(match command {
		"stat" => {
			let path = path()?;
			Value::Object(stat(&path).map_err(|e| io_error(e, &path))?)
		}
		"realpath" => {
			let path = path()?;
			Value::String(fs::canonicalize(&path).map_err(|e| io_error(e, &path))?.to_string_lossy().into_owned())
		}
		"readdir" => {
			let path = path()?;
			let mut entries = Vec::new();
			for entry in fs::read_dir(&path).map_err(|e| io_error(e, &path))? {
				// Like upstream: skip entries that fail (e.g. permission denied).
				let Ok(entry) = entry else { continue };
				let Ok(kind) = entry.file_type() else { continue };
				let kind = if kind.is_symlink() {
					let Ok(kind) = file_type(&entry.path()) else { continue };
					kind
				} else if kind.is_file() {
					FILE
				} else if kind.is_dir() {
					DIRECTORY
				} else {
					0
				};
				entries.push(Value::Array(vec![Value::String(entry.file_name().to_string_lossy().into_owned()), Value::Int(kind)]));
			}
			Value::Array(entries)
		}
		"readFile" => {
			let path = path()?;
			Value::VSBuffer(fs::read(&path).map_err(|e| io_error(e, &path))?)
		}
		"writeFile" => {
			write_file(&path()?, arg_bytes(args, 1), &arg_json(args, 2))?;
			Value::Undefined
		}
		"open" => {
			let path = path()?;
			let opts = arg_json(args, 1);
			let write = opts["create"] == true;
			let file = if write {
				open_for_write(&path, &opts)?
			} else {
				if path.is_dir() {
					return Err(fs_error("EntryIsADirectory", "File is a directory"));
				}
				File::open(&path).map_err(|e| io_error(e, &path))?
			};
			let id = next_handle.fetch_add(1, Ordering::Relaxed) + 1;
			handles.lock().unwrap().insert(id, (Arc::new(file), write));
			Value::Int(id)
		}
		"close" => {
			if let Some((file, write)) = handles.lock().unwrap().remove(&(arg_u64(args, 0) as i32))
				&& write
			{
				let _ = file.sync_data(); // upstream: fdatasync, errors only logged
			}
			Value::Undefined
		}
		"read" => {
			let file = handle(0)?;
			let pos = arg_u64(args, 1);
			// Never allocate past the end of the file or 64 MiB: a huge length would abort the process.
			// Only a regular file has a meaningful size: FIFOs and devices report 0.
			let meta = file.metadata().map_err(|e| fs_error("Unknown", e.to_string()))?;
			let remaining = if meta.is_file() { meta.len().saturating_sub(pos) } else { u64::MAX };
			let mut buf = vec![0; arg_u64(args, 2).min(remaining).min(64 << 20) as usize];
			let n = file.read_at(&mut buf, pos).map_err(|e| fs_error("Unknown", e.to_string()))?;
			buf.truncate(n);
			Value::Array(vec![Value::VSBuffer(buf), Value::Int(n as i32)])
		}
		"write" => {
			let file = handle(0)?;
			let data = arg_bytes(args, 2);
			let (offset, length) = (arg_u64(args, 3) as usize, arg_u64(args, 4) as usize);
			let data = offset.checked_add(length).and_then(|end| data.get(offset..end)).ok_or_else(|| CallError::message("write: range out of bounds"))?;
			file.write_all_at(data, arg_u64(args, 1)).map_err(|e| fs_error("Unknown", e.to_string()))?;
			Value::Int(length as i32)
		}
		"mkdir" => {
			let path = path()?;
			fs::create_dir(&path).map_err(|e| io_error(e, &path))?;
			Value::Undefined
		}
		"delete" => {
			let path = path()?;
			let opts = arg_json(args, 1);
			if opts["useTrash"] == true {
				// electron-main override: `shell.trashItem`, failures are `Unknown`.
				let name = path.file_name().unwrap_or_default().to_string_lossy();
				// NSFileManager trashItemAtURL like Electron, not the default osascript-to-Finder (needs Apple Events permission).
				let mut trash = trash::TrashContext::new();
				trash::macos::TrashContextExtMacos::set_delete_method(&mut trash, trash::macos::DeleteMethod::NsFileManager);
				trash.delete(&path).map_err(|e| fs_error("Unknown", format!("Failed to move '{name}' to the trash ({e})")))?;
			} else {
				delete(&path, opts["recursive"] == true).map_err(|e| io_error(e, &path))?;
			}
			Value::Undefined
		}
		"rename" | "renameFileAtomic" | "copy" => {
			let (from, to) = (path()?, arg_path(args, 1)?);
			if from == to {
				return Ok(Value::Undefined); // node.js no-op
			}
			let is_copy = command == "copy";
			validate_move_copy(&from, &to, is_copy, arg_json(args, 2)["overwrite"] == true, command == "renameFileAtomic")?;
			let result = match command {
				"copy" => copy(&from, &to),
				"rename" => rename(&from, &to),
				_ => fs::rename(&from, &to), // upstream `renameAtomic`: no copy fallback
			};
			result.map_err(|e| io_error(e, &from))?;
			Value::Undefined
		}
		"cloneFile" => {
			let (from, to) = (path()?, arg_path(args, 1)?);
			if from == to || same_path_ignoring_case(&from, &to) {
				return Ok(Value::Undefined);
			}
			// Optimistically assume the parent exists, create it on ENOENT (upstream does the same).
			let result = fs::copy(&from, &to).or_else(|e| match (e.kind(), to.parent()) {
				(ErrorKind::NotFound, Some(parent)) => fs::create_dir_all(parent).and_then(|()| fs::copy(&from, &to)),
				_ => Err(e),
			});
			result.map_err(|e| io_error(e, &from))?;
			Value::Undefined
		}
		_ => return Err(CallError::message(format!("IPC Command {command} not found"))),
	})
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
	// Upstream's second step: a DELETE under an also-deleted folder is redundant. Shortest paths first.
	let mut out: Vec<(PathBuf, i32)> = out.into_iter().flatten().collect();
	let mut deleted: Vec<PathBuf> = out.iter().filter(|(_, k)| *k == 2).map(|(p, _)| p.clone()).collect();
	deleted.sort_by_key(|p| p.components().count());
	let mut kept: Vec<PathBuf> = Vec::new();
	for p in deleted {
		if !kept.iter().any(|k| p.starts_with(k)) {
			kept.push(p);
		}
	}
	out.retain(|(p, k)| *k != 2 || kept.contains(p));
	out
}

impl Channel {
	/// `watch(sessionId, req, resource, opts)`: a no-op when the session has no `fileChange`
	/// listener, like upstream. Events are collected for `WATCH_DELAY`, filtered and coalesced.
	/// shortcut: no `ThrottledWorker` chunking (upstream sends 500 changes per 200 ms at most);
	/// add it if a huge change burst floods the renderer.
	fn watch(&self, args: &[Value]) -> Result<(), CallError> {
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
		self.watchers.lock().unwrap().insert(watch_key(args), watcher);
		Ok(())
	}
}

/// Session id and request id; a tuple so "s1"+"12" can never equal "s11"+"2".
fn watch_key(args: &[Value]) -> (String, String) {
	(arg_json(args, 0).as_str().unwrap_or_default().to_owned(), arg_json(args, 1).to_string())
}

impl ServerChannel for Channel {
	fn call(&self, _ctx: &str, command: &str, arg: Value) -> BoxFuture<'static, Result<Value, CallError>> {
		let args = match arg {
			Value::Array(args) => args,
			other => vec![other],
		};
		match command {
			"watch" => ready(self.watch(&args).map(|()| Value::Undefined)).boxed(),
			"unwatch" => {
				self.watchers.lock().unwrap().remove(&watch_key(&args));
				ready(Ok(Value::Undefined)).boxed()
			}
			_ => {
				let (command, handles, next_handle) = (command.to_owned(), self.handles.clone(), self.next_handle.clone());
				async move {
					tauri::async_runtime::spawn_blocking(move || run(&command, &args, &handles, &next_handle))
						.await
						.map_err(|e| CallError::message(e.to_string()))?
				}
				.boxed()
			}
		}
	}

	fn listen(&self, _ctx: &str, event: &str, arg: Value) -> Result<EventStream, CallError> {
		let args = match arg {
			Value::Array(args) => args,
			other => vec![other],
		};
		match event {
			"fileChange" => {
				let (sender, receiver) = unbounded();
				self.sessions.lock().unwrap().insert(arg_json(&args, 0).as_str().unwrap_or_default().to_owned(), sender);
				Ok(receiver.boxed())
			}
			"readFileStream" => {
				let (sender, receiver) = unbounded();
				let path = arg_path(&args, 0);
				let opts = arg_json(&args, 1);
				std::thread::spawn(move || {
					if let Err(CallError::Error(error)) = path.and_then(|path| read_stream(&path, &opts, &sender)) {
						// `transformErrorForSerialization`: the client rebuilds the error from `code`.
						let code = error.name.strip_suffix(" (FileSystemError)").unwrap_or("Unknown");
						let _ = sender.unbounded_send(Value::Object(json!({ "$isError": true, "name": error.name, "message": error.message, "code": code })));
					}
					let _ = sender.unbounded_send(Value::String("end".into()));
				});
				Ok(receiver.boxed())
			}
			_ => Err(CallError::message(format!("Unknown event {event}"))),
		}
	}
}

/// `readFileIntoStream` with 256 KB chunks. Stops early when the listener goes away.
/// shortcut: `opts.limits` is ignored (the client checks sizes from `stat` first).
fn read_stream(path: &Path, opts: &Json, sender: &UnboundedSender<Value>) -> Result<(), CallError> {
	if path.is_dir() {
		return Err(fs_error("EntryIsADirectory", "File is a directory"));
	}
	let file = File::open(path).map_err(|e| io_error(e, path))?;
	let mut pos = opts["position"].as_f64().unwrap_or(0.0) as u64;
	let mut remaining = opts["length"].as_f64().map(|l| l as u64);
	loop {
		let size = remaining.map_or(256 * 1024, |r| r.min(256 * 1024)) as usize;
		if size == 0 {
			return Ok(());
		}
		let mut buf = vec![0; size];
		let n = file.read_at(&mut buf, pos).map_err(|e| io_error(e, path))?;
		if n == 0 {
			return Ok(());
		}
		buf.truncate(n);
		pos += n as u64;
		remaining = remaining.map(|r| r - n as u64);
		if sender.unbounded_send(Value::VSBuffer(buf)).is_err() {
			return Ok(());
		}
	}
}

#[cfg(test)]
mod tests {
	use super::*;
	use std::time::Duration;

	fn uri(path: &Path) -> Value {
		Value::Object(crate::window_config::file_uri(path))
	}

	fn call(channel: &Channel, command: &str, args: Vec<Value>) -> Result<Value, CallError> {
		tauri::async_runtime::block_on(channel.call("window:1", command, Value::Array(args)))
	}

	fn error_name(result: Result<Value, CallError>) -> String {
		match result {
			Err(CallError::Error(e)) => e.name,
			other => panic!("expected an error, got {other:?}"),
		}
	}

	fn temp_dir() -> PathBuf {
		let dir = std::env::temp_dir().join(format!("tenacity-files-{}", uuid::Uuid::new_v4()));
		fs::create_dir_all(&dir).unwrap();
		dir.canonicalize().unwrap()
	}

	#[test]
	fn read_write_stat_and_error_names() {
		let dir = temp_dir();
		let c = Channel::default();
		let file = dir.join("a.txt");
		let opts = |v: Json| Value::Object(v);

		call(&c, "writeFile", vec![uri(&file), Value::VSBuffer(b"hello".to_vec()), opts(json!({ "create": true, "overwrite": false, "unlock": false, "atomic": { "postfix": ".vsctmp" } }))]).unwrap();
		assert_eq!(call(&c, "readFile", vec![uri(&file)]).unwrap(), Value::VSBuffer(b"hello".to_vec()));
		assert!(!dir.join("a.txt.vsctmp").exists());
		let no_overwrite = opts(json!({ "create": true, "overwrite": false, "unlock": false, "atomic": false }));
		assert_eq!(error_name(call(&c, "writeFile", vec![uri(&file), Value::VSBuffer(vec![]), no_overwrite])), "EntryExists (FileSystemError)");

		let Value::Object(st) = call(&c, "stat", vec![uri(&file)]).unwrap() else { panic!() };
		assert_eq!((st["type"].as_i64(), st["size"].as_u64()), (Some(1), Some(5)));
		// Locked follows the owner's write bit only, like upstream.
		fs::set_permissions(&file, fs::Permissions::from_mode(0o464)).unwrap();
		let Value::Object(st) = call(&c, "stat", vec![uri(&file)]).unwrap() else { panic!() };
		assert_eq!(st["permissions"].as_i64(), Some(2));
		fs::set_permissions(&file, fs::Permissions::from_mode(0o644)).unwrap();
		assert!(st["mtime"].as_u64().unwrap() > 1_600_000_000_000);
		assert_eq!(error_name(call(&c, "stat", vec![uri(&dir.join("missing"))])), "EntryNotFound (FileSystemError)");
		assert_eq!(error_name(call(&c, "readFile", vec![uri(&dir)])), "EntryIsADirectory (FileSystemError)");
		assert_eq!(error_name(call(&c, "readdir", vec![uri(&file)])), "EntryNotADirectory (FileSystemError)");

		// open / write / read / close
		let fd = call(&c, "open", vec![uri(&dir.join("b.bin")), opts(json!({ "create": true, "unlock": false }))]).unwrap();
		assert_eq!(call(&c, "write", vec![fd.clone(), Value::Int(0), Value::VSBuffer(b"xxabcxx".to_vec()), Value::Int(2), Value::Int(3)]).unwrap(), Value::Int(3));
		call(&c, "close", vec![fd]).unwrap();
		let fd = call(&c, "open", vec![uri(&dir.join("b.bin")), opts(json!({ "create": false }))]).unwrap();
		assert_eq!(call(&c, "read", vec![fd.clone(), Value::Int(1), Value::Int(10)]).unwrap(), Value::Array(vec![Value::VSBuffer(b"bc".to_vec()), Value::Int(2)]));
		// A huge length is clamped to the file size instead of aborting on allocation.
		let huge = Value::Object(json!(1e15));
		assert_eq!(call(&c, "read", vec![fd.clone(), Value::Int(1), huge.clone()]).unwrap(), Value::Array(vec![Value::VSBuffer(b"bc".to_vec()), Value::Int(2)]));
		// offset + length overflowing is a range error, not a panic.
		assert!(call(&c, "write", vec![fd.clone(), Value::Int(0), Value::VSBuffer(b"x".to_vec()), Value::Int(1), huge]).is_err());
		call(&c, "close", vec![fd]).unwrap();

		// mkdir / readdir / copy / rename / delete
		call(&c, "mkdir", vec![uri(&dir.join("sub"))]).unwrap();
		assert_eq!(error_name(call(&c, "mkdir", vec![uri(&dir.join("sub"))])), "EntryExists (FileSystemError)");
		let Value::Array(mut entries) = call(&c, "readdir", vec![uri(&dir)]).unwrap() else { panic!() };
		entries.sort_by_key(|e| format!("{e:?}"));
		assert_eq!(entries.len(), 3);
		assert!(entries.contains(&Value::Array(vec![Value::String("sub".into()), Value::Int(2)])));
		let overwrite = |o: bool| opts(json!({ "overwrite": o }));
		call(&c, "copy", vec![uri(&file), uri(&dir.join("sub/c.txt")), overwrite(false)]).unwrap();
		assert_eq!(error_name(call(&c, "copy", vec![uri(&file), uri(&dir.join("sub/c.txt")), overwrite(false)])), "EntryExists (FileSystemError)");
		call(&c, "rename", vec![uri(&dir.join("sub")), uri(&dir.join("sub2")), overwrite(false)]).unwrap();
		assert_eq!(fs::read(dir.join("sub2/c.txt")).unwrap(), b"hello");
		call(&c, "cloneFile", vec![uri(&file), uri(&dir.join("new/dir/d.txt"))]).unwrap();
		assert_eq!(fs::read(dir.join("new/dir/d.txt")).unwrap(), b"hello");
		// rmdir on a non-empty folder: ENOTEMPTY, which upstream maps to Unknown.
		assert_eq!(error_name(call(&c, "delete", vec![uri(&dir.join("sub2")), opts(json!({ "recursive": false, "useTrash": false }))])), "Unknown (FileSystemError)");
		call(&c, "delete", vec![uri(&dir.join("sub2")), opts(json!({ "recursive": true, "useTrash": false }))]).unwrap();
		assert!(!dir.join("sub2").exists());
		assert_eq!(call(&c, "realpath", vec![uri(&file)]).unwrap(), Value::String(file.to_string_lossy().into_owned()));
		fs::remove_dir_all(dir).unwrap();
	}

	#[test]
	fn read_file_stream_sends_chunks_then_end() {
		let dir = temp_dir();
		let file = dir.join("big.bin");
		fs::write(&file, vec![7u8; 300 * 1024]).unwrap();
		let c = Channel::default();
		let events: Vec<Value> = tauri::async_runtime::block_on(c.listen("w", "readFileStream", Value::Array(vec![uri(&file), Value::Object(json!({}))])).unwrap().collect());
		assert!(matches!(&events[..], [Value::VSBuffer(a), Value::VSBuffer(b), Value::String(end)] if a.len() == 256 * 1024 && b.len() == 44 * 1024 && end == "end"));

		let events: Vec<Value> = tauri::async_runtime::block_on(c.listen("w", "readFileStream", Value::Array(vec![uri(&dir.join("nope")), Value::Object(json!({}))])).unwrap().collect());
		let [Value::Object(error), Value::String(_)] = &events[..] else { panic!("{events:?}") };
		assert_eq!((error["name"].as_str(), error["code"].as_str()), (Some("EntryNotFound (FileSystemError)"), Some("EntryNotFound")));
		fs::remove_dir_all(dir).unwrap();
	}

	type Events = EventStream;

	fn start_watch(c: &Channel, dir: &Path, opts: Json) -> Events {
		let events = c.listen("w", "fileChange", Value::Array(vec![Value::String("s1".into())])).unwrap();
		call(c, "watch", vec![Value::String("s1".into()), Value::String("r1".into()), uri(dir), Value::Object(opts)]).unwrap();
		std::thread::sleep(Duration::from_millis(300)); // FSEvents needs a moment to start
		events
	}

	/// Every `(file name, type)` reported within `ms`.
	fn collect(events: &mut Events, ms: u64) -> Vec<(String, i64)> {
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
		assert!(c.watchers.lock().unwrap().is_empty());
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
