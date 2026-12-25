# Architecture

## Processes

| process | language | replaces (upstream) | why it exists |
|---|---|---|---|
| **Main**: `src-tauri` | Rust | Electron main process: `src/main.ts`, `src/vs/code/electron-main`, `src/vs/platform/*/electron-main` | windows, menus, dialogs, files, storage, lifecycle, protocols, IPC hub |
| **Workbench** (one per window) | TypeScript in WKWebView | Electron renderer | the UI. Unchanged upstream code minus stripped features |
| **Extension host** (one per window) | Node | Electron utility process | extensions are JavaScript; no way around Node |
| **Shared process** | Node | Electron utility process | extension install/update/scan + Open VSX gallery. Reuses upstream node-layer code |
| **Pty host** | Node + `node-pty` | Electron utility process | terminal backend. *Temporary*: may move to Rust `portable-pty` |
| **Python tools** | Rust binaries (`ruff`, `ty`) | Microsoft's Python/Pylance | language servers, see `PYTHON.md` |

Gone entirely: agent host, Copilot, file-watcher utility process (Rust `notify` in main
replaces it), GPU/crash/tracing processes, remote server.

## Renderer ↔ main

The workbench reaches native code **only** through `window.vscode`, which `preload/preload.js`
creates (upstream: `src/vs/base/parts/sandbox/electron-browser/preload.ts`):

| `window.vscode` member | Tenacity implementation |
|---|---|
| `ipcRenderer.send('vscode:hello')` | `invoke('vscode_hello', {onMessage: Channel})`. Creates the window's `ChannelServer` in Rust |
| `ipcRenderer.send('vscode:message', bytes)` | `invoke('vscode_message', <raw bytes>)`. One RPC frame, sent in order through a queue |
| main → renderer `vscode:message` | Rust `Channel::send(Raw(bytes))`; the preload emits it to `vscode:message` listeners |
| other `ipcRenderer.send/invoke('vscode:*')` | `vscode_send` / `vscode_invoke` with JSON args (named channels, see AUDIT.md) |
| main → renderer named events (`vscode:openFiles`, …) | same `Channel`, JSON `{channel, args}` |
| `ipcMessagePort.acquire` | **not yet**: Rust-brokered ports to Node processes (PLAN step 7) |
| `webFrame.setZoomLevel(l)` | `webview.setZoom(1.2^l)` |
| `webUtils.getPathForFile` | `''` for now; Tauri drag-drop events later |
| `process.*` | static boot info injected by Rust (`__TENACITY_BOOT__`), `versions` **without** `electron` |
| `context.resolveConfiguration()` | `invoke('vscode_invoke', {channel: 'vscode:windowConfig'})` → Rust builds `INativeWindowConfiguration` (`src/vs/platform/window/common/window.ts`) |

### The RPC protocol
`crates/vscode-ipc` is a byte-exact port of `src/vs/base/parts/ipc/common/ipc.ts`:
- `value.rs`: the 7-type value codec (Undefined, String, Buffer, VSBuffer, Array, Object=JSON, Int=VQL i32).
- `message.rs`: frames. Requests: Promise 100, Cancel 101, EventListen 102, EventDispose 103.
  Responses: Initialize 200, Success 201, Error 202, ErrorObj 203, EventFire 204.
- `server.rs`: `ChannelServer` + the `ServerChannel` trait (`call` / `listen`).

A Rust service implements `ServerChannel` and is registered under the **upstream channel name**
in `src-tauri/src/ipc.rs::vscode_hello`. The TS side (`ProxyChannel.toService(...)`) stays the
same. Errors keep their `name` (file-system errors are told apart by name, for example
`EntryNotFound (FileSystemError)`).

## Main-process services: upstream → Rust

The `electron-main` paths below are upstream files, deleted here on 2026-12-26 (read them in the initial commit, `9e39aa22`).
Channel names are taken from `src/vs/code/electron-main/app.ts` (`registerChannel` calls). Module
paths are where each one goes. **Ported so far (2026-12-01):** `vscode:windowConfig`,
`vscode:fetchShellEnv`, `logger`, `storage`, `localFilesystem`. Create each other module when you
port it, not before.

| channel | upstream source | Rust module (to create) | notes |
|---|---|---|---|
| `vscode:windowConfig` (named) | `platform/windows/electron-main/windowImpl.ts` (config build), `platform/window/common/window.ts` | `window_config.rs` | first thing the workbench asks for |
| `logger` | `platform/log/electron-main` | `services/logger.rs` | write to `<userData>/logs` |
| `storage` | `platform/storage/electron-main`, `base/parts/storage/node/storage.ts` | `services/storage.rs` (rusqlite) | same `state.vscdb`, `ItemTable (key TEXT UNIQUE ON CONFLICT REPLACE, value BLOB)` |
| `localFilesystem` | `platform/files/node/diskFileSystemProvider.ts` + `diskFileSystemProviderServer.ts` | `services/files.rs` (+ `notify` watcher) | errors must use upstream names |
| `nativeHost` | `platform/native/electron-main/nativeHostMainService.ts` (102 methods) | `services/native_host.rs` | port only methods kept features call |
| `workspaces` | `platform/workspaces/electron-main` | `services/workspaces.rs` | recents, untitled workspaces |
| `menubar` | `platform/menubar/electron-main/menubar.ts` | `services/menubar.rs` | native macOS menu |
| `url` | `platform/url/electron-main` | `services/url.rs` | `tenacity://` deep links |
| `launch` | `platform/launch/electron-main` | `services/launch.rs` | `tenacity` CLI → running instance |
| `encryption` | `platform/encryption/electron-main` | `services/encryption.rs` | macOS Keychain (`security-framework` crate) |
| `keyboardLayout` | `platform/keyboardLayout/electron-main` | `services/keyboard_layout.rs` | macOS TIS |
| `extensionHostStarter` | `platform/extensions/electron-main/extensionHostStarter.ts` | `services/ext_host.rs` | spawns Node ext host (named-pipe mode) |
| `localPty` | `platform/terminal/electron-main` | `services/pty.rs` | proxies to Node pty host |
| `update` | `platform/update/electron-main` | `services/update.rs` | foundation only (`tauri-plugin-updater`) |
| `webview` | `platform/webview/electron-main` | `services/webview.rs` | find-in-page etc. + loopback origin |
| `externalTerminal` | `platform/externalTerminal/electron-main` | `services/external_terminal.rs` | open Terminal.app |
| `extensionhostdebugservice` | `platform/debug/electron-main` | `services/ext_host_debug.rs` | extension debugging |
| `userDataProfiles` | `platform/userDataProfile/electron-main` | `services/profiles.rs` | **default profile only** (profiles UI is stripped) |
| `policy`, `nativeManagedSettings`, `fileManagedSettings` | `platform/policy` | n/a | enterprise policy: **strip** |
| `diagnostics`, `process`, `sign`, `sandboxHelper`, `meteredConnection`, browserView, `webContentExtractor`, MCP, onboarding, `utilityProcessWorker` | various | n/a | **strip** (see STRIPPED.md) |

Lifecycle, window management, backups and single-instance are not channels; they're plain
Rust in `src-tauri` (port of `lifecycleMainService.ts`, `windowsMainService.ts`,
`backupMainService.ts`).

## Protocols

| scheme | status | notes |
|---|---|---|
| `vscode-file://vscode-app/<abs path>` | **done** (`src-tauri/src/protocol.rs`) | serves only under allowed roots (app root now; add extensions dir, global storage and workspace storage when those exist, as upstream does) |
| `vscode-webview://` | todo | WebKit won't run service workers on custom schemes: serve webviews from a token-protected `http://127.0.0.1:<port>` origin instead |
| `file://` | todo | upstream blocks it in the renderer; do the same |

## Paths (macOS)

| what | path | upstream equivalent |
|---|---|---|
| app root (`out/`, `extensions/`) | dev: repo checkout (`TENACITY_APP_ROOT` overrides); bundled: `Tenacity OSS.app/Contents/Resources` | `appRoot` |
| user data | `~/Library/Application Support/Tenacity OSS` | `~/Library/Application Support/Code - OSS` |
| extensions | `~/.tenacity-oss/extensions` (from `product.json#dataFolderName`) | `~/.vscode-oss/extensions` |
