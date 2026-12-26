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
creates (it replaces Electron's `preload.ts`):

| `window.vscode` member | Tenacity implementation |
|---|---|
| `ipcRenderer.send('vscode:hello')` | `invoke('vscode_hello', {onMessage: Channel})`. Creates the window's `ChannelServer` in Rust |
| `ipcRenderer.send('vscode:message', bytes)` | `invoke('vscode_message', <raw bytes>)`. One RPC frame, sent in order through a queue |
| main → renderer `vscode:message` | Rust `Channel::send(Raw(bytes))`; the preload emits it to `vscode:message` listeners |
| other `ipcRenderer.send/invoke('vscode:*')` | `vscode_send` / `vscode_invoke` with JSON args (named channels, see AUDIT.md) |
| main → renderer named events (`vscode:openFiles`, …) | same `Channel`, JSON `{channel, args}` |
| `ipcMessagePort.acquire` | ports to the Node processes, brokered by Rust (`services/message_port.rs`, W50) |
| `webFrame.setZoomLevel(l)` | `webview.setZoom(1.2^l)` |
| `webUtils.getPathForFile` | `''`: WebKit doesn't expose paths, so a window can't see the path of a dropped file |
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
Channel names are taken from `src/vs/code/electron-main/app.ts` (`registerChannel` calls). All
of them are ported; the module paths are relative to `src-tauri/src`.

| channel | upstream source | Rust module | notes |
|---|---|---|---|
| `vscode:windowConfig` (named) | `platform/windows/electron-main/windowImpl.ts` (config build), `platform/window/common/window.ts` | `window_config.rs` | first thing the workbench asks for |
| `logger` | `platform/log/electron-main` | `services/logger.rs` | write to `<userData>/logs` |
| `storage` | `platform/storage/electron-main`, `base/parts/storage/node/storage.ts` | `services/storage.rs` (rusqlite) | same `state.vscdb`, `ItemTable (key TEXT UNIQUE ON CONFLICT REPLACE, value BLOB)` |
| `localFilesystem` | `platform/files/node/diskFileSystemProvider.ts` + `diskFileSystemProviderServer.ts` | `services/files.rs` (+ `notify` watcher) | errors must use upstream names |
| `nativeHost` | `platform/native/electron-main/nativeHostMainService.ts` (102 methods) | `services/native_host.rs` | port only methods kept features call |
| `workspaces` | `platform/workspaces/electron-main` | `services/workspaces.rs` | recents, untitled workspaces |
| `menubar` | `platform/menubar/electron-main/menubar.ts` | `services/menubar.rs` | native macOS menu |
| `url` | `platform/url/electron-main` | `services/url.rs` | `tenacity://` deep links |
| `launch` | `platform/launch/electron-main` | `launch.rs` (a Unix socket, not a channel) | `tenacity` CLI → running instance |
| `encryption` | `platform/encryption/electron-main` | `services/encryption.rs` | macOS Keychain (`security-framework` crate) |
| `keyboardLayout` | `platform/keyboardLayout/electron-main` | `services/keyboard_layout.rs` | macOS TIS |
| `extensionHostStarter` | `platform/extensions/electron-main/extensionHostStarter.ts` | `services/extension_host_starter.rs` | spawns Node ext host (named-pipe mode) |
| `localPty` | `platform/terminal/electron-main` | `services/pty_host.rs` | proxies to Node pty host |
| `update` | `platform/update/electron-main` | `services/update.rs` | foundation only (`tauri-plugin-updater`) |
| `webview` | `platform/webview/electron-main` | `services/webview.rs` | no-op (W67); pages come from `webview_server.rs` |
| `externalTerminal` | `platform/externalTerminal/electron-main` | `services/external_terminal.rs` | open Terminal.app |
| `extensionhostdebugservice` | `platform/debug/electron-main` | `services/extension_host_debug.rs` | extension debugging |
| `userDataProfiles` | `platform/userDataProfile/electron-main` | `services/profiles.rs` | **default profile only** (profiles UI is stripped) |
| `policy`, `nativeManagedSettings`, `fileManagedSettings` | `platform/policy` | n/a | enterprise policy: **strip** |
| `diagnostics`, `process`, `sign`, `sandboxHelper`, `meteredConnection`, browserView, `webContentExtractor`, MCP, onboarding, `utilityProcessWorker` | various | n/a | **strip** (see STRIPPED.md) |

Lifecycle, window management, backups and single-instance are not channels; they're plain
Rust in `src-tauri` (port of `lifecycleMainService.ts`, `windowsMainService.ts`,
`backupMainService.ts`):

- **How a folder comes in:** the command line (`window_config.rs` `parse_args`), a second launch (`launch.rs`),
  macOS open events from Finder, the Dock and `open` (`services/open_files.rs`), the menu and the workbench. Every
  path from outside is normalized first: the workspace id and the backup folder are hashes of the path text, so
  `/a` and `/a/` would be two workspaces.
- **Session:** the open folders are saved in `<userData>/windows.json` and reopened at the next start (W51).
- **Title bar:** drawn by the workbench; Tauri's drag script moves and zooms the window (W80).

## Protocols

| scheme | status | notes |
|---|---|---|
| `vscode-file://vscode-app/<abs path>` | **done** (`src-tauri/src/protocol.rs`) | serves only under allowed roots (app root, extensions, global and workspace storage); frames may open only our own two pages (W57) |
| `vscode-webview://` | **replaced** (`src-tauri/src/webview_server.rs`, W14) | WebKit won't run service workers on custom schemes, so webviews load from a token-protected loopback origin, `http://<id>.localhost:<port>` |
| `file://` | **blocked** as a page or frame | the navigation guard refuses it (W57) |

## Paths (macOS)

| what | path | upstream equivalent |
|---|---|---|
| app root (`out/`, `extensions/`) | dev: repo checkout (`TENACITY_APP_ROOT` overrides); bundled: `Tenacity.app/Contents/Resources/app` | `appRoot` |
| user data | `~/Library/Application Support/Tenacity`; debug builds: `tenacity-dev` | `~/Library/Application Support/Code - OSS` |
| extensions | `~/.tenacity/extensions` (from `product.json#dataFolderName`) | `~/.vscode-oss/extensions` |
