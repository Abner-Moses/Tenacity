//! `storage` channel. Port of `StorageDatabaseChannel` (`platform/storage/electron-main/storageIpc.ts`)
//! over the same SQLite files `storageMain.ts` / `base/parts/storage/node/storage.ts` use.
//!
//! Differences from upstream, on purpose:
//! - No in-memory item cache: each call goes straight to SQLite (the window caches anyway).
//!   Calls run on the IPC thread, in arrival order, so writes can't be reordered.
//! - Default profile only (profiles UI is stripped): any `profile` means application storage,
//!   which is what upstream does for profiles that use default storage.
//! - No telemetry session-date keys on init (telemetry is stripped).

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

use futures::future::{BoxFuture, FutureExt, ready};
use futures::stream::StreamExt;
use rusqlite::{Connection, OptionalExtension, params};
use serde_json::{Value as Json, json};
use vscode_ipc::{CallError, EventStream, ServerChannel, Value};

pub struct Channel {
	/// `<userData>/User/globalStorage/state.vscdb`
	application: PathBuf,
	/// `<home>/<sharedDataFolderName>/sharedStorage/state.vscdb`
	application_shared: PathBuf,
	/// `<userData>/User/workspaceStorage`
	workspace_home: PathBuf,
	open: Mutex<HashMap<PathBuf, Connection>>,
}

impl Channel {
	pub fn new(user_data_dir: &Path, shared_data_dir: &Path) -> Self {
		let user = user_data_dir.join("User");
		Self {
			application: user.join("globalStorage/state.vscdb"),
			application_shared: shared_data_dir.join("sharedStorage/state.vscdb"),
			workspace_home: user.join("workspaceStorage"),
			open: Mutex::default(),
		}
	}

	/// `withStorageInitialized`: workspace, else (default) profile / application, else shared.
	fn database_path(&self, arg: &Json) -> Result<PathBuf, CallError> {
		let workspace = &arg["workspace"];
		if workspace.is_object() {
			let id = workspace["id"].as_str().unwrap_or_default();
			// The id becomes a folder name; upstream ids are md5 hashes or numbers.
			if id.is_empty() || !id.chars().all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_') {
				return Err(CallError::message(format!("Invalid workspace id: {id}")));
			}
			return Ok(self.workspace_home.join(id).join("state.vscdb"));
		}
		Ok(if arg["profile"].is_null() && arg["applicationShared"] == true { self.application_shared.clone() } else { self.application.clone() })
	}

	pub(super) fn handle(&self, command: &str, arg: Json) -> Result<Value, CallError> {
		if command == "isUsed" {
			// `isEqualOrParent(storage.path, path)` over the open databases.
			let path = arg["payload"].as_str().map(Path::new);
			return Ok(Value::Object(path.is_some_and(|p| self.open.lock().unwrap().keys().any(|db| db.starts_with(p))).into()));
		}
		let path = self.database_path(&arg)?;
		let mut open = self.open.lock().unwrap();
		if !open.contains_key(&path) {
			let db = open_database(&path, &arg["workspace"]).map_err(|e| CallError::message(format!("Unable to open storage {}: {e}", path.display())))?;
			open.insert(path.clone(), db);
		}
		let db = open.get_mut(&path).unwrap();
		run(db, command, &arg).map_err(|e| match e {
			Error::Sql(e) => CallError::message(format!("Storage {}: {e}", path.display())),
			Error::Call(e) => e,
		})
	}
}

enum Error {
	Sql(rusqlite::Error),
	Call(CallError),
}

impl From<rusqlite::Error> for Error {
	fn from(e: rusqlite::Error) -> Self {
		Error::Sql(e)
	}
}

fn run(db: &mut Connection, command: &str, arg: &Json) -> Result<Value, Error> {
	Ok(match command {
		"getItems" => {
			let mut stmt = db.prepare("SELECT key, value FROM ItemTable")?;
			let rows = stmt.query_map([], |row| Ok(json!([row.get::<_, String>(0)?, text(row.get_ref(1)?)])))?;
			Value::from_json(Json::Array(rows.collect::<Result<_, _>>()?))
		}
		"updateItems" => {
			let tx = db.transaction()?;
			for item in arg["insert"].as_array().into_iter().flatten() {
				tx.execute("INSERT INTO ItemTable VALUES (?1, ?2)", params![item[0].as_str(), item[1].as_str()])?;
			}
			for key in arg["delete"].as_array().into_iter().flatten() {
				tx.execute("DELETE FROM ItemTable WHERE key = ?1", params![key.as_str()])?;
			}
			tx.commit()?;
			Value::Undefined
		}
		"getValue" => get(db, arg["key"].as_str().unwrap_or_default())?.map_or(Value::Undefined, Value::String),
		"compareAndSwap" => {
			let key = arg["key"].as_str().unwrap_or_default();
			let current = get(db, key)?;
			let mut result = json!({ "swapped": current.as_deref() == arg["expectedValue"].as_str() });
			if result["swapped"] == true {
				db.execute("INSERT INTO ItemTable VALUES (?1, ?2)", params![key, arg["newValue"].as_str()])?;
				result["currentValue"] = arg["newValue"].clone();
			} else if let Some(current) = current {
				result["currentValue"] = current.into();
			}
			Value::Object(result)
		}
		"optimize" => {
			db.execute_batch("VACUUM")?;
			Value::Undefined
		}
		// `getFallbackApplicationStorageItems` is only used by the stripped sessions window.
		_ => return Err(Error::Call(CallError::message(format!("Call not found: {command}")))),
	})
}

fn get(db: &Connection, key: &str) -> rusqlite::Result<Option<String>> {
	db.query_row("SELECT value FROM ItemTable WHERE key = ?1", [key], |row| Ok(text(row.get_ref(0)?))).optional()
}

/// Values are written as TEXT, but the column is a BLOB and old databases may hold blobs.
fn text(value: rusqlite::types::ValueRef<'_>) -> String {
	match value {
		rusqlite::types::ValueRef::Text(b) | rusqlite::types::ValueRef::Blob(b) => String::from_utf8_lossy(b).into_owned(),
		_ => String::new(),
	}
}

/// `SQLiteStorageDatabase.doConnect`, plus `prepareWorkspaceStorageFolder` (writes `workspace.json`
/// next to a new workspace database).
fn open_database(path: &Path, workspace: &Json) -> rusqlite::Result<Connection> {
	let folder = path.parent().expect("database path has a folder");
	if !folder.exists() {
		let _ = std::fs::create_dir_all(folder);
		let meta = match (&workspace["uri"], &workspace["configPath"]) {
			(uri, _) if uri.is_object() => Some(json!({ "folder": uri_string(uri) })),
			(_, config) if config.is_object() => Some(json!({ "workspace": uri_string(config) })),
			_ => None,
		};
		if let Some(meta) = meta {
			let _ = std::fs::write(folder.join("workspace.json"), serde_json::to_string_pretty(&meta).unwrap());
		}
	}
	let db = Connection::open(path)?;
	db.execute_batch("PRAGMA user_version = 1; CREATE TABLE IF NOT EXISTS ItemTable (key TEXT UNIQUE ON CONFLICT REPLACE, value BLOB);")?;
	Ok(db)
}

/// `URI#toString()` for a `file:` URI: `encodeURIComponentFast` keeps unreserved chars and `/`.
/// shortcut: `file:` with an empty authority only (what local windows send); others need the full
/// `_asFormatted` port.
fn uri_string(uri: &Json) -> String {
	const PATH: &percent_encoding::AsciiSet = &percent_encoding::NON_ALPHANUMERIC.remove(b'-').remove(b'.').remove(b'_').remove(b'~').remove(b'/');
	let path = uri["path"].as_str().unwrap_or_default();
	format!("{}://{}", uri["scheme"].as_str().unwrap_or("file"), percent_encoding::utf8_percent_encode(path, PATH))
}

impl ServerChannel for Channel {
	fn call(&self, _ctx: &str, command: &str, arg: Value) -> BoxFuture<'static, Result<Value, CallError>> {
		ready(self.handle(command, arg.into_json())).boxed()
	}

	fn listen(&self, _ctx: &str, event: &str, _arg: Value) -> Result<EventStream, CallError> {
		match event {
			// Upstream fires `{ changed?: [key, value][], deleted?: key[] }` for changes another window
			// made. shortcut: one window, so it never fires; broadcast updateItems with multi-window.
			"onDidChangeStorage" => Ok(futures::stream::pending().boxed()),
			_ => Err(CallError::message(format!("Event not found: {event}"))),
		}
	}
}

#[cfg(test)]
mod tests {
	use super::*;

	#[test]
	fn items_values_swap_and_workspace_meta() {
		let dir = std::env::temp_dir().join(format!("tenacity-storage-{}", uuid::Uuid::new_v4()));
		let channel = Channel::new(&dir.join("data"), &dir.join("shared"));
		let app = json!({ "profile": null, "workspace": null });
		let call = |command: &str, arg: Json| channel.handle(command, arg).unwrap();

		call("updateItems", json!({ "insert": [["a", "1"], ["b", "2"]], "delete": ["x"] }));
		call("updateItems", json!({ "insert": [["a", "3"]], "delete": ["b"] }));
		assert_eq!(call("getItems", app.clone()), Value::Array(vec![Value::Array(vec![Value::String("a".into()), Value::String("3".into())])]));
		assert!(dir.join("data/User/globalStorage/state.vscdb").exists());

		let shared = |extra: Json| {
			let mut arg = json!({ "applicationShared": true });
			arg.as_object_mut().unwrap().extend(extra.as_object().unwrap().clone());
			arg
		};
		assert_eq!(call("getValue", shared(json!({ "key": "k" }))), Value::Undefined);
		assert_eq!(call("compareAndSwap", shared(json!({ "key": "k", "newValue": "v" }))), Value::Object(json!({ "swapped": true, "currentValue": "v" })));
		assert_eq!(call("compareAndSwap", shared(json!({ "key": "k", "expectedValue": "w", "newValue": "z" }))), Value::Object(json!({ "swapped": false, "currentValue": "v" })));
		assert_eq!(call("getValue", shared(json!({ "key": "k" }))), Value::String("v".into()));
		assert!(dir.join("shared/sharedStorage/state.vscdb").exists());

		let workspace = json!({ "workspace": { "id": "abc123", "uri": { "scheme": "file", "path": "/tmp/my folder" } } });
		call("updateItems", json!({ "workspace": workspace["workspace"], "insert": [["w", "1"]] }));
		let meta = std::fs::read_to_string(dir.join("data/User/workspaceStorage/abc123/workspace.json")).unwrap();
		assert_eq!(serde_json::from_str::<Json>(&meta).unwrap(), json!({ "folder": "file:///tmp/my%20folder" }));
		call("optimize", workspace.clone());

		assert_eq!(call("isUsed", json!({ "payload": dir.join("data/User/workspaceStorage").to_str() })), Value::Object(true.into()));
		assert_eq!(call("isUsed", json!({ "payload": "/elsewhere" })), Value::Object(false.into()));
		assert!(channel.handle("getItems", json!({ "workspace": { "id": "../x" } })).is_err());
		std::fs::remove_dir_all(dir).unwrap();
	}
}
