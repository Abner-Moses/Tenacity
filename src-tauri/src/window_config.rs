//! `vscode:windowConfig`: the `INativeWindowConfiguration` the workbench boots from
//! (`src/vs/platform/window/common/window.ts`). Port of the config object built in
//! `windowsMainService.ts` (`doOpenInBrowserWindow`) and `windowImpl.ts` (`load`), plus the
//! paths of `environmentMainService` / `userDataPath.ts`.

use std::path::{Path, PathBuf};

use serde_json::{Value, json};

/// Running out of sources (`out/` from `pnpm run compile`), like upstream's `VSCODE_DEV`.
/// shortcut: debug builds are dev, release builds are "built"; revisit when packaging lands (step 11).
pub const DEV: bool = cfg!(debug_assertions);

/// Everything the main process decides once per launch.
pub struct Main {
	pub app_root: PathBuf,
	pub product: Value,
	pub user_data_dir: PathBuf,
	pub logs_path: PathBuf,
	pub machine_id: String,
}

impl Main {
	pub fn new(app_root: PathBuf) -> std::io::Result<Self> {
		let product = product(&app_root)?;
		let user_data_dir = user_data_dir(&product);
		let logs_path = user_data_dir.join("logs").join(chrono::Local::now().format("%Y%m%dT%H%M%S").to_string());
		std::fs::create_dir_all(&logs_path)?;
		let machine_id = machine_id(&user_data_dir)?;
		let main = Self { app_root, product, user_data_dir, logs_path, machine_id };
		// Upstream main creates it (code/electron-main/main.ts); the shared process watches it.
		std::fs::create_dir_all(main.extensions_path())?;
		Ok(main)
	}

	/// `~/<sharedDataFolderName>`: application-wide shared storage.
	pub fn shared_data_dir(&self) -> PathBuf {
		dirs::home_dir().unwrap_or_default().join(self.product["sharedDataFolderName"].as_str().unwrap_or(".tenacity-oss-shared"))
	}

	/// `~/<dataFolderName>/extensions` (environmentService.extensionsPath).
	fn extensions_path(&self) -> PathBuf {
		dirs::home_dir().unwrap_or_default().join(self.product["dataFolderName"].as_str().unwrap_or_default()).join("extensions")
	}

	/// Folders `vscode-file://` may serve: app root, extensions, global and workspace storage
	/// (`protocolMainService.ts` constructor).
	pub fn protocol_roots(&self) -> Vec<PathBuf> {
		let user = self.user_data_dir.join("User");
		vec![self.app_root.clone(), self.extensions_path(), user.join("globalStorage"), user.join("workspaceStorage")]
	}

	pub fn workbench_html(&self) -> PathBuf {
		self.app_root.join(format!("out/vs/code/electron-browser/workbench/workbench{}.html", if DEV { "-dev" } else { "" }))
	}

	/// `<userData>/Backups/<id>` (`registerFolderBackup` / `registerWorkspaceBackup`): for a folder the id is
	/// md5 of the lowercased fsPath (`getFolderHash`), for a `.code-workspace` it is the workspace id, which is the same formula.
	/// shortcut: no backup for an empty window (upstream makes a random-id folder per window) and no `backupWorkspaces`
	/// state metadata; add both with 3.5 (`getDirtyWorkspaces`).
	fn backup_path(&self, folder: &Path) -> Option<PathBuf> {
		let path = self.user_data_dir.join("Backups").join(workspace_id(folder));
		std::fs::create_dir_all(&path).ok()?;
		Some(path)
	}

	/// The default profile (profiles UI is stripped): `toUserDataProfile` in userDataProfile.ts.
	/// Built alone so `vscode_hello` doesn't pay for the whole window config (it walks `out/` in dev).
	pub fn profile(&self) -> serde_json::Value {
		let user = self.user_data_dir.join("User");
		serde_json::json!({
			"id": "__default__profile__",
			"name": "Default",
			"isDefault": true,
			"location": file_uri(&user),
			"globalStorageHome": file_uri(&user.join("globalStorage")),
			"settingsResource": file_uri(&user.join("settings.json")),
			"keybindingsResource": file_uri(&user.join("keybindings.json")),
			"tasksResource": file_uri(&user.join("tasks.json")),
			"snippetsHome": file_uri(&user.join("snippets")),
			"promptsHome": file_uri(&user.join("prompts")),
			// Upstream (node/userDataProfile.ts): `<extensionsPath>/extensions.json`.
			"extensionsResource": file_uri(&self.extensions_path().join("extensions.json")),
			"mcpResource": file_uri(&user.join("mcp.json")),
			"languageModelsResource": file_uri(&user.join("chatLanguageModels.json")),
			"agentPluginsHome": file_uri(&user.join("agent-plugins")),
			"cacheHome": file_uri(&self.user_data_dir.join("CachedProfilesData/__default__profile__")),
		})
	}

	pub fn window_config(&self, window_id: u32, folder: Option<&Path>, dark: bool) -> Value {
		let user = self.user_data_dir.join("User");
		let profile = self.profile();
		let (release, hostname) = uname();
		json!({
			"_": [],
			"logsPath": self.logs_path,
			"windowId": window_id,
			"mainPid": std::process::id(),
			"appRoot": self.app_root,
			"execPath": std::env::current_exe().ok(),
			"userEnv": {},
			"product": self.product,
			"zoomLevel": 0,
			// Unbuilt sources keep English inline; there is no nls.messages.json (bootstrap-esm.ts).
			"nls": { "messages": [], "language": null },
			"cssModules": if DEV { css_modules(&self.app_root.join("out")) } else { Vec::new() },
			"machineId": self.machine_id,
			"sqmId": "",
			"devDeviceId": self.machine_id,
			"isPortable": false,
			"profiles": { "home": file_uri(&user.join("profiles")), "all": [profile.clone()], "profile": profile },
			"homeDir": std::env::var("HOME").unwrap_or_default(),
			"tmpDir": std::env::temp_dir(),
			"userDataDir": self.user_data_dir,
			"workspace": folder.and_then(workspace),
			"backupPath": folder.and_then(|f| self.backup_path(f)),
			"isInitialStartup": true,
			"logLevel": 3, // LogLevel.Info
			"loggers": [],
			"colorScheme": { "dark": dark, "highContrast": false },
			"perfMarks": [],
			"os": { "release": release, "hostname": hostname, "arch": crate::node_arch() },
		})
	}
}

/// The folder or `.code-workspace` file from the command line (`tenacity <folder>`), if any.
/// Normalized like upstream's `sanitizeFilePath`, so `../proj` and `proj/` get the same workspace id as `/abs/proj`.
pub fn startup_folder() -> std::io::Result<Option<PathBuf>> {
	std::env::args().skip(1).find(|a| !a.is_empty() && !a.starts_with('-')).map(|a| absolute_folder(&a)).transpose()
}

fn absolute_folder(arg: &str) -> std::io::Result<PathBuf> {
	std::path::absolute(arg).map(|p| crate::protocol::normalize(&p))
}

/// `UriComponents` of a `file:` URI.
pub fn file_uri(path: &Path) -> Value {
	json!({ "scheme": "file", "authority": "", "path": path.to_string_lossy(), "query": "", "fragment": "" })
}

/// product.json, adjusted like `platform/product/common/product.ts` does for sources.
fn product(app_root: &Path) -> std::io::Result<Value> {
	let read = |name: &str| -> std::io::Result<Value> { Ok(serde_json::from_slice(&std::fs::read(app_root.join(name))?)?) };
	let mut product = read("product.json")?;
	if DEV {
		for key in ["nameShort", "nameLong"] {
			product[key] = format!("{} Dev", product[key].as_str().unwrap_or_default()).into();
		}
		product["dataFolderName"] = format!("{}-dev", product["dataFolderName"].as_str().unwrap_or_default()).into();
	}
	if product.get("version").is_none() {
		product["version"] = read("package.json")?["version"].clone();
	}
	Ok(product)
}

/// `userDataPath.ts`: `VSCODE_APPDATA`, else the platform's app data folder, named after the product.
fn user_data_dir(product: &Value) -> PathBuf {
	// shortcut: upstream's fixed dev name; `--user-data-dir` and portable mode aren't ported yet.
	let name = if DEV { "tenacity-oss-dev" } else { product["nameShort"].as_str().unwrap_or("Tenacity OSS") };
	match std::env::var_os("VSCODE_APPDATA") {
		Some(dir) => PathBuf::from(dir).join(name),
		None => dirs::config_dir().expect("app data folder").join(name),
	}
}

/// A random id kept in `<userData>/machineid`.
/// shortcut: upstream hashes a MAC address; telemetry is stripped, so a stable random id will do.
fn machine_id(user_data_dir: &Path) -> std::io::Result<String> {
	let path = user_data_dir.join("machineid");
	match std::fs::read_to_string(&path) {
		Ok(id) => Ok(id.trim().to_owned()),
		Err(_) => {
			let id = uuid::Uuid::new_v4().to_string();
			std::fs::write(&path, &id)?;
			Ok(id)
		}
	}
}

/// The `IRecent` main adds for an opened path: a workspace file or a folder.
pub fn recent(path: &Path) -> Value {
	if path.extension().is_some_and(|e| e == "code-workspace") {
		return json!({ "workspace": { "id": workspace_id(path), "configPath": file_uri(path) } });
	}
	json!({ "folderUri": file_uri(path) })
}

/// `IWorkspaceIdentifier` of a `.code-workspace` file, else the folder's identifier.
pub fn workspace(path: &Path) -> Option<Value> {
	if path.extension().is_some_and(|e| e == "code-workspace") {
		return Some(json!({ "id": workspace_id(path), "configPath": file_uri(path) }));
	}
	folder_workspace(path)
}

/// Port of `getWorkspaceIdentifier` (`platform/workspaces/node/workspaces.ts`), non-Linux: md5 of the lowercased path.
fn workspace_id(path: &Path) -> String {
	format!("{:x}", md5::compute(path.to_string_lossy().to_lowercase()))
}

/// `ISingleFolderWorkspaceIdentifier`. Port of `getSingleFolderWorkspaceIdentifier`
/// (`platform/workspaces/node/workspaces.ts`): the id must stay byte-identical to upstream's.
fn folder_workspace(folder: &Path) -> Option<Value> {
	let meta = std::fs::metadata(folder).ok().filter(|m| m.is_dir())?;
	Some(json!({ "id": folder_id(&folder.to_string_lossy(), meta.created().ok()), "uri": file_uri(folder) }))
}

fn folder_id(fs_path: &str, birthtime: Option<std::time::SystemTime>) -> String {
	// Salted with the birth time in whole ms (JS `Date#getTime`); unknown or 0 adds nothing.
	let ms = birthtime.and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok()).map_or(0, |d| d.as_millis());
	let salt = if ms == 0 { String::new() } else { ms.to_string() };
	format!("{:x}", md5::compute(format!("{fs_path}{salt}")))
}

/// Dev only: every CSS file under `out/`, relative and sorted (`cssDevService.ts`). The workbench
/// turns them into an import map so `import './x.css'` works without a bundler.
fn css_modules(out: &Path) -> Vec<String> {
	let mut found = Vec::new();
	let mut dirs = vec![out.to_path_buf()];
	while let Some(dir) = dirs.pop() {
		for entry in std::fs::read_dir(&dir).into_iter().flatten().flatten() {
			let path = entry.path();
			if path.is_dir() {
				dirs.push(path);
			} else if path.extension().is_some_and(|e| e == "css") {
				found.push(path.strip_prefix(out).unwrap().to_string_lossy().replace('\\', "/"));
			}
		}
	}
	found.sort();
	found
}

/// Node's `os.release()` and `os.hostname()`.
pub fn uname() -> (String, String) {
	#[cfg(unix)]
	// SAFETY: `uname` fills a zeroed struct of NUL-terminated C strings.
	unsafe {
		let mut u: libc::utsname = std::mem::zeroed();
		if libc::uname(&mut u) == 0 {
			let s = |f: &[libc::c_char]| std::ffi::CStr::from_ptr(f.as_ptr()).to_string_lossy().into_owned();
			return (s(&u.release), s(&u.nodename));
		}
	}
	(String::new(), String::new())
}

#[cfg(test)]
mod tests {
	use super::*;

	#[test]
	fn startup_folder_is_normalized() {
		let cwd = std::env::current_dir().unwrap();
		let expected = cwd.parent().unwrap().join("proj");
		assert_eq!(absolute_folder("../proj").unwrap(), expected);
		assert_eq!(absolute_folder("../x/./../proj/").unwrap(), expected);
		assert_eq!(absolute_folder(expected.to_str().unwrap()).unwrap(), expected);
	}

	#[test]
	fn folder_id_matches_node() {
		// Expected values computed with Node: createHash('md5').update(fsPath).update(String(ms)).
		let t = std::time::UNIX_EPOCH + std::time::Duration::from_micros(1_700_000_000_123_456);
		assert_eq!(folder_id("/tmp/a", Some(t)), "59876e323b0d12aa04d32b7558d2731e");
		assert_eq!(folder_id("/tmp/a", None), "4a95409c024057266531d5bf11909beb");
	}

	#[test]
	fn window_config_embeds_the_default_profile() {
		let main = Main { app_root: PathBuf::new(), product: json!({}), user_data_dir: PathBuf::from("/u"), logs_path: PathBuf::new(), machine_id: String::new() };
		assert_eq!(main.window_config(1, None, false)["profiles"]["profile"], main.profile());
		assert_eq!(main.profile()["settingsResource"]["path"], "/u/User/settings.json");
	}

	#[test]
	fn backup_path_is_md5_of_lowercased_folder() {
		// Node: createHash('md5').update('/some/Path'.toLowerCase()).digest('hex'), the same as `getFolderHash` on macOS.
		assert_eq!(workspace_id(Path::new("/some/Path")), "c6182edbc8e4bd421532c19d56375555");
		let dir = std::env::temp_dir().join(format!("tenacity-backup-{}", std::process::id()));
		let main = Main { app_root: PathBuf::new(), product: json!({}), user_data_dir: dir.clone(), logs_path: PathBuf::new(), machine_id: String::new() };
		let path = main.backup_path(Path::new("/some/Path")).unwrap();
		assert_eq!(path, dir.join("Backups").join(workspace_id(Path::new("/some/Path"))));
		assert!(path.is_dir());
		std::fs::remove_dir_all(dir).unwrap();
	}

	#[test]
	fn workspace_id_matches_node() {
		// Node: createHash('md5').update('/tmp/a.code-workspace').digest('hex'); the path is lowercased first.
		assert_eq!(workspace_id(Path::new("/tmp/A.code-workspace")), "91a75295685cd304c170df607c273c66");
	}
}
