//! `vscode:windowConfig`: the `INativeWindowConfiguration` the workbench boots from
//! (`src/vs/platform/window/common/window.ts`). Port of the config object built in
//! `windowsMainService.ts` (`doOpenInBrowserWindow`) and `windowImpl.ts` (`load`), plus the
//! paths of `environmentMainService` / `userDataPath.ts`.

use std::path::{Path, PathBuf};

use serde_json::{Value, json};
use tauri::window::Color;

/// Debug build: `VSCODE_DEV`, renderer errors to stderr, `-dev` user-data dir.
pub const DEV: bool = cfg!(debug_assertions);

/// Whether the workbench runs from unbundled sources (`workbench-dev.html` + import map for CSS).
/// shortcut: the .app ships unbundled `out/` (no gulp bundle step yet, W-bundle), so this is true unless the
/// bundled `workbench.desktop.main.css` exists; drop it when a bundle step exists.
fn unbundled(app_root: &Path) -> bool {
	!app_root.join("out/vs/workbench/workbench.desktop.main.css").exists()
}

/// Everything the main process decides once per launch.
pub struct Main {
	pub app_root: PathBuf,
	pub product: Value,
	pub user_data_dir: PathBuf,
	pub logs_path: PathBuf,
	pub machine_id: String,
	/// Loopback webview server (W14): port and URL token.
	pub webview: (u16, String),
}

impl Main {
	pub fn new(app_root: PathBuf) -> std::io::Result<Self> {
		let product = product(&app_root)?;
		let user_data_dir = user_data_dir(&product);
		let logs_path = user_data_dir.join("logs").join(chrono::Local::now().format("%Y%m%dT%H%M%S").to_string());
		std::fs::create_dir_all(&logs_path)?;
		let machine_id = machine_id(&user_data_dir)?;
		let webview = crate::webview_server::start(&app_root)?;
		let main = Self { app_root, product, user_data_dir, logs_path, machine_id, webview };
		// Upstream main creates it (code/electron-main/main.ts); the shared process watches it.
		std::fs::create_dir_all(main.extensions_path())?;
		Ok(main)
	}

	/// `~/<sharedDataFolderName>`: application-wide shared storage.
	pub fn shared_data_dir(&self) -> PathBuf {
		dirs::home_dir().unwrap_or_default().join(self.product["sharedDataFolderName"].as_str().unwrap_or(".tenacity-shared"))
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
		self.app_root.join(format!("out/vs/code/electron-browser/workbench/workbench{}.html", if unbundled(&self.app_root) { "-dev" } else { "" }))
	}

	/// The only `vscode-file://` documents a frame may navigate to: the workbench and the web worker extension host.
	pub fn pages(&self) -> [PathBuf; 2] {
		[self.workbench_html(), self.app_root.join("out/vs/workbench/services/extensions/worker/webWorkerExtensionHostIframe.html")]
	}

	/// Remembers the open folders for the next start (upstream `WindowsStateHandler`).
	/// shortcut: folders only, no window size or position, and `window.restoreWindows` is ignored (always "all"); add when asked.
	pub fn save_session(&self, folders: &[PathBuf]) {
		let json = serde_json::to_vec(folders).map_err(std::io::Error::from);
		if let Err(e) = json.and_then(|json| std::fs::write(self.user_data_dir.join("windows.json"), json)) {
			eprintln!("Tenacity: cannot save the open windows: {e}");
		}
	}

	/// The folders to reopen, without those that are gone.
	pub fn saved_session(&self) -> Vec<PathBuf> {
		let json = std::fs::read(self.user_data_dir.join("windows.json")).unwrap_or_default();
		let folders: Vec<PathBuf> = serde_json::from_slice(&json).unwrap_or_default();
		folders.into_iter().filter(|f| f.exists()).collect()
	}

	/// Remembers the theme's background for the next window (upstream `themeMainService.saveWindowSplash`).
	/// shortcut: the color only, not the splash's part layout; add it when window sizes are restored (W51).
	pub fn save_background(&self, color: &str) {
		let valid = color.parse::<Color>().map_err(std::io::Error::other);
		if let Err(e) = valid.and_then(|_| std::fs::write(self.user_data_dir.join("background"), color)) {
			eprintln!("Tenacity: cannot save the window background: {e}");
		}
	}

	/// The saved background, else the default theme's (Dark 2026 `editor.background`).
	pub fn background(&self) -> Color {
		let saved = std::fs::read_to_string(self.user_data_dir.join("background")).unwrap_or_default();
		saved.parse().unwrap_or(Color(0x12, 0x13, 0x14, 0xff))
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

	pub fn window_config(&self, window_id: u32, folder: Option<&Path>, files: Vec<Value>, dark: bool) -> Value {
		let user = self.user_data_dir.join("User");
		let profile = self.profile();
		let (release, hostname) = uname();
		let mut config = json!({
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
			"cssModules": if unbundled(&self.app_root) { css_modules(&self.app_root.join("out")) } else { Vec::new() },
			"machineId": self.machine_id,
			"sqmId": "",
			"devDeviceId": self.machine_id,
			"isPortable": false,
			"profiles": { "home": file_uri(&user.join("profiles")), "all": [profile.clone()], "profile": profile },
			"homeDir": std::env::var("HOME").unwrap_or_default(),
			"tmpDir": std::env::temp_dir(),
			"userDataDir": self.user_data_dir,
			"filesToOpenOrCreate": files,
			"isInitialStartup": true,
			"logLevel": 3, // LogLevel.Info
			"loggers": [],
			"colorScheme": { "dark": dark, "highContrast": false },
			"perfMarks": [],
			"os": { "release": release, "hostname": hostname, "arch": crate::node_arch() },
			// `{{uuid}}` stays literal: the workbench swaps in a per-webview hash.
			"webviewEndpoint": format!("http://{{{{uuid}}}}.localhost:{}/{}", self.webview.0, self.webview.1),
		});
		// Absent, not `null`, for an empty window: `toWorkspaceIdentifier` only treats `undefined` as "no backup path".
		if let Some(workspace) = folder.and_then(workspace) {
			config["workspace"] = workspace;
		}
		if let Some(backup) = folder.and_then(|f| self.backup_path(f)) {
			config["backupPath"] = json!(backup);
		}
		config
	}
}

/// What the command line asks for: a folder or `.code-workspace` file, and files to open in it.
#[derive(Debug, Default, PartialEq)]
pub struct Launch {
	pub folder: Option<PathBuf>,
	pub files: Vec<FileArg>,
}

/// A file from the command line with its `--goto` (line, column).
#[derive(Debug, PartialEq)]
pub struct FileArg {
	pub path: PathBuf,
	pub selection: Option<(u32, u32)>,
}

impl Launch {
	pub fn ipaths(&self) -> Vec<Value> {
		self.files.iter().map(|f| path_to_open(&f.path, f.selection)).collect()
	}
}

/// `tenacity [--goto] [<folder|workspace>] [<file>...]`, like upstream's `windowsMainService`: an existing directory
/// or a `.code-workspace` is the folder, any other path is a file (a missing one is opened to be created).
/// Paths are normalized like upstream's `sanitizeFilePath`. With `--goto`, `file:line[:col]` sets the selection.
/// shortcut: only the first folder is opened (upstream opens one window per folder), other flags are ignored.
pub fn parse_args(args: impl IntoIterator<Item = String>) -> std::io::Result<Launch> {
	let args: Vec<String> = args.into_iter().filter(|a| !a.is_empty()).collect();
	let goto = args.iter().any(|a| a == "--goto" || a == "-g");
	let mut launch = Launch::default();
	for arg in args.iter().filter(|a| !a.starts_with('-')) {
		let (path, selection) = split_goto(arg, goto);
		let path = absolute_folder(path)?;
		if path.is_dir() || path.is_file() && path.extension().is_some_and(|e| e == "code-workspace") {
			launch.folder.get_or_insert(path);
		} else {
			launch.files.push(FileArg { path, selection });
		}
	}
	Ok(launch)
}

/// `file:12:3` -> (`file`, line 12, column 3), unless the whole argument exists or `--goto` is off.
fn split_goto(arg: &str, goto: bool) -> (&str, Option<(u32, u32)>) {
	if !goto || Path::new(arg).exists() {
		return (arg, None);
	}
	let (mut path, mut nums) = (arg, Vec::new());
	while nums.len() < 2
		&& let Some((head, n)) = path.rsplit_once(':')
		&& !head.is_empty()
		&& let Ok(n) = n.parse::<u32>()
	{
		nums.push(n);
		path = head;
	}
	match nums[..] {
		[] => (arg, None),
		[line] => (path, Some((line, 1))),
		[column, line] => (path, Some((line, column))),
		_ => unreachable!(),
	}
}

/// `IPath` of a file to open: `{ fileUri, options?: { selection } }` (`pathsToEditors` reads only `options`).
pub fn path_to_open(path: &Path, selection: Option<(u32, u32)>) -> Value {
	let mut ipath = json!({ "fileUri": file_uri(path) });
	if let Some((line, column)) = selection.filter(|(line, _)| *line > 0) {
		ipath["options"] = json!({ "selection": { "startLineNumber": line, "startColumn": column.max(1) } });
	}
	ipath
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
	let name = if DEV { "tenacity-dev" } else { product["nameShort"].as_str().unwrap_or("Tenacity") };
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
	fn session_and_background_survive_a_restart() {
		let dir = std::env::temp_dir().join(format!("tenacity-session-{}", std::process::id()));
		std::fs::create_dir_all(&dir).unwrap();
		let main = Main { app_root: PathBuf::new(), product: json!({}), user_data_dir: dir.clone(), logs_path: PathBuf::new(), machine_id: String::new(), webview: (1, String::new()) };
		assert!(main.saved_session().is_empty());
		main.save_session(&[dir.join("gone"), dir.clone()]);
		assert_eq!(main.saved_session(), std::slice::from_ref(&dir));
		std::fs::write(dir.join("windows.json"), "broken").unwrap();
		assert!(main.saved_session().is_empty());

		let default = main.background();
		main.save_background("red;}");
		assert_eq!(main.background(), default);
		main.save_background("#fafafd");
		assert_eq!(main.background(), Color(0xfa, 0xfa, 0xfd, 0xff));
		std::fs::remove_dir_all(&dir).unwrap();
	}

	#[test]
	fn args_split_into_folder_and_files() {
		let dir = std::env::temp_dir().join(format!("tenacity-args-{}", std::process::id()));
		std::fs::create_dir_all(&dir).unwrap();
		let (file, d) = (dir.join("a.ts"), dir.to_str().unwrap().to_owned());
		std::fs::write(&file, "").unwrap();
		let args = |a: &[&str]| parse_args(a.iter().map(|s| s.to_string())).unwrap();
		let f = file.to_str().unwrap();
		let missing = dir.join("new.txt");
		let got = args(&["-n", "", &d, f, missing.to_str().unwrap(), "/x/w.code-workspace"]);
		assert_eq!(got.folder, Some(dir.clone()));
		assert_eq!(got.ipaths(), vec![path_to_open(&file, None), path_to_open(&missing, None), path_to_open(Path::new("/x/w.code-workspace"), None)]);
		let ws = dir.join("w.code-workspace");
		std::fs::write(&ws, "").unwrap();
		assert_eq!(args(&[ws.to_str().unwrap(), &d]).folder, Some(ws));
		assert_eq!(args(&[f]).folder, None);
		assert_eq!(args(&["/x/w.code-workspace"]).folder, None);
		assert_eq!(args(&[]), Launch::default());
		std::fs::remove_dir_all(dir).unwrap();
	}

	#[test]
	fn goto_sets_the_selection() {
		assert_eq!(split_goto("/x/a.ts:12:3", true), ("/x/a.ts", Some((12, 3))));
		assert_eq!(split_goto("/x/a.ts:12", true), ("/x/a.ts", Some((12, 1))));
		assert_eq!(split_goto("/x/a.ts:12:3", false), ("/x/a.ts:12:3", None));
		assert_eq!(split_goto("/x/a.ts", true), ("/x/a.ts", None));
		assert_eq!(split_goto("/x/a.ts:b", true), ("/x/a.ts:b", None));
		let sel = path_to_open(Path::new("/x/a.ts"), Some((12, 3)))["options"]["selection"].clone();
		assert_eq!(sel, json!({ "startLineNumber": 12, "startColumn": 3 }));
		assert!(path_to_open(Path::new("/x/a.ts"), Some((0, 3))).get("options").is_none());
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
		let main = Main { app_root: PathBuf::new(), product: json!({}), user_data_dir: PathBuf::from("/u"), logs_path: PathBuf::new(), machine_id: String::new(), webview: (7, "tok".into()) };
		let config = main.window_config(1, None, Vec::new(), false);
		assert_eq!(config["webviewEndpoint"], "http://{{uuid}}.localhost:7/tok");
		assert_eq!(config["profiles"]["profile"], main.profile());
		// An empty window (files, no folder) has neither key: `null` would crash `toWorkspaceIdentifier`.
		assert!(config.get("workspace").is_none() && config.get("backupPath").is_none());
		assert_eq!(main.profile()["settingsResource"]["path"], "/u/User/settings.json");
	}

	#[test]
	fn backup_path_is_md5_of_lowercased_folder() {
		// Node: createHash('md5').update('/some/Path'.toLowerCase()).digest('hex'), the same as `getFolderHash` on macOS.
		assert_eq!(workspace_id(Path::new("/some/Path")), "c6182edbc8e4bd421532c19d56375555");
		let dir = std::env::temp_dir().join(format!("tenacity-backup-{}", std::process::id()));
		let main = Main { app_root: PathBuf::new(), product: json!({}), user_data_dir: dir.clone(), logs_path: PathBuf::new(), machine_id: String::new(), webview: (1, String::new()) };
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
