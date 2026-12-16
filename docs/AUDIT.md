# Audit: how Code-OSS depends on Electron

Taken from Code-OSS 1.150.0 (Electron 43.8.13, Node 24.22.3). The generated detail (every file,
API, channel and addon) is in `electron-api-inventory.md`. Regenerate it with
`node scripts/audit-electron-usage.mjs > docs/electron-api-inventory.md`.

## The short version

- **About 96% of the code never touches Electron.** VS Code is split into layers, and a build check
  (`valid-layers-check`) stops code from crossing them:

  | layer | lines | needs Electron? |
  |---|---:|---|
  | `common` | 623k | no (plain TypeScript) |
  | `browser` | 1.47M | no (standard web APIs) |
  | `node` | 390k | no (plain Node) |
  | `electron-browser` (renderer) | 67k | only through `window.vscode` |
  | `electron-main` (main process) | 34k | yes: 57 files, 52 Electron APIs |
  | `electron-utility` | 1.3k | yes (`process.parentPort`) |

- **The UI reaches Electron through one object.** Each window runs sandboxed. Its only link to
  native code is `window.vscode`, set up by a 256-line preload script. That gives it IPC
  send/receive, a way to receive a direct pipe, zoom, dropped-file paths, process info and the
  window config. Tenacity supplies the same object (`preload/preload.js`), so the 320
  `electron-browser` files and the whole `browser` layer run unchanged.

- **IPC is mostly one generic RPC channel.** After `vscode:hello`, every service call travels as
  binary frames on `vscode:message`. 23 services are exposed this way (`nativeHost`, `storage`,
  `localFilesystem`, `menubar`, `workspaces`, …). Besides that there are only **8 named requests**
  from the window and about **40 named events** pushed to it. **The core workbench never uses
  synchronous IPC** (only the integrated browser did, and it's being removed). That matters,
  because Tauri has no sync IPC.

- **The main process is ordinary logic with Electron at the edges.** It opens windows, builds menus,
  shows dialogs, serves files, keeps state in SQLite, tracks recent workspaces, backs up dirty files
  and starts the helper processes. Tenacity rewrites this part in Rust and keeps the same channel
  names and message shapes (map in `ARCHITECTURE.md`).

## The hard parts

1. **Direct pipes (MessagePorts).** The extension host, terminal backend and shared process talk
   to the window over pipes that Electron creates and hands to both ends. Tauri can't hand a pipe
   to another process, so the Rust main process routes the bytes and each end still sees a
   normal pipe (PLAN step 7).
2. **The web engine is WebKit, not Chromium.**

   | concern | finding | what to do |
   |---|---|---|
   | `EditContext` text input (Chromium-only) | the editor checks for it (`editorConfiguration.ts`: `typeof EditContext === 'function'`) and falls back to its textarea | nothing |
   | platform detection | `platform.ts`: `window.vscode.process` ⇒ native; `process.versions.electron` ⇒ Electron | preload omits `electron` |
   | Trusted Types | created through `createTrustedTypesPolicy`, which returns `undefined` when unsupported | nothing |
   | service workers on `vscode-webview://` | WebKit doesn't run them on custom schemes | loopback HTTP origin (PLAN step 8) |
   | dropped-file paths (`webUtils.getPathForFile`) | not available in WebKit | Tauri native drag-drop events |
   | ES modules over a custom scheme | needs correct MIME + CORS (`protocol.rs` sends both) | verify first on macOS (PLAN step 2.4) |
   | Tauri sees `vscode-file://` as a remote origin | IPC is blocked unless allowed | `capabilities/workbench.json` `remote.urls` |
3. **Native Node addons** are compiled for Electron's ABI (`package.json#nativeBuild` targets
   Electron 43). They need rebuilding for Node 24. Several go away entirely: SQLite and file
   watching move to Rust, and the policy watcher is stripped.

## Main-process subsystems (what each needs from the OS)

| subsystem | Electron APIs used | Tenacity (Rust) |
|---|---|---|
| app lifecycle, single instance, open-file/URL | `app` events, `requestSingleInstanceLock` | Tauri `RunEvent`, single-instance + deep-link plugins |
| windows | `BrowserWindow` (~50 methods), `webContents` | `WebviewWindow` |
| menus | `Menu`, `MenuItem` | Tauri `menu` |
| dialogs | `dialog.*` | `rfd` / dialog plugin |
| native host (102 methods) | clipboard, shell, screen, themes, power | Tauri APIs + small crates (`trash`, `open`) |
| protocols | `protocol.handle` | `register_uri_scheme_protocol` ✅ |
| IPC | `ipcMain`, `MessageChannelMain` | `vscode-ipc` ✅ + pipe broker |
| helper processes | `utilityProcess.fork` | `std::process::Command` running bundled Node |
| secrets | `safeStorage` | macOS Keychain (`keyring`) |
| Chromium internals (tracing, crash reporter, GPU info, screen capture) | n/a | dropped |

## Named IPC channels the window uses
Requests (window → main): `vscode:hello`, `vscode:message`, `vscode:windowConfig`,
`vscode:fetchShellEnv`, `vscode:notifyZoomLevel`, `vscode:registerAuxiliaryWindow`,
`vscode:reloadWindow`, `vscode:openDevTools`, `vscode:toggleDevTools`,
`vscode:createPtyHostMessageChannel`. The full list of events pushed to the window is in
`electron-api-inventory.md`. The `vscode:browserView:*`, chat, agents and onboarding ones
disappear with stripping.

## Step 6 checklist

The manual gate for ROADMAP Level 3 (3.11), run by hand on macOS (manual checks). Tick each line when it passes.

- [ ] Menus work: every workbench menu shows in the native menu bar, and a shortcut runs its command.
- [ ] Open and save dialogs work: File > Open File…, Open Folder… and Save As… show native dialogs.
- [ ] File > Open Recent lists folders opened before, also after a restart.
- [ ] Quitting with unsaved changes asks first.
- [ ] Reopening the app restores the session (folder, editors, unsaved edits).
- [ ] `tenacity .` in a terminal opens that folder in the running app.

## Findings log
Add facts you learn while porting here, dated, one line each.

- 2026-12-01: Tauri 2 compiles and runs the `src-tauri` skeleton on Linux (WebKitGTK 2.52) under `xvfb-run`.
- 2026-12-01: `product.json` keys `serverApplicationName`, `serverDataFolderName` and
  `tunnelApplicationName` are read only by code that's being stripped (remote server, agent host,
  tunnels, chat/MCP sandboxes), so removing them is safe once that code is gone.
- 2026-12-01 (macOS 27, arm64): `cargo test --workspace` green. Node 24 from Homebrew's keg-only
  `node@24` (24.23.0; `preinstall` accepts any 24.x ≥ .nvmrc). `pnpm install` ≈ 3 min cold, needs the
  W16 override; native addons (`spdlog`, `sqlite3`, `node-pty`, `@parcel/watcher`, `native-keymap`)
  load in plain Node. No Electron binary is installed (`preinstall` still fetches Electron *headers*).
- 2026-12-01: `postinstall` linked `.claude/` to the deleted `.github/copilot-instructions.md` and set
  `blame.ignoreRevsFile` to the deleted `.git-blame-ignore-revs`; both removed from `build/npm/postinstall.ts`.
- 2026-12-01: `pnpm run compile` (client + copilot) takes **55 s** on an M-series Mac, 0 errors.
- 2026-12-01: **WKWebView loads ES modules over `vscode-file://`** (the risk in PLAN 2.4 is retired):
  `workbench.html` → `workbench.js` (`type="module"`) → its `import` of `partsSplash.js` are all
  served; the window then waits on `vscode:windowConfig` as expected.
