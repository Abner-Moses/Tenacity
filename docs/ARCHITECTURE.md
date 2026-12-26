# Architecture

How Tenacity works, for someone about to change it. To build and run it, see [`DEVELOPING.md`](DEVELOPING.md).

## The idea

VS Code is two programs: a **workbench** (the whole user interface, in TypeScript, running in a web page) and a
**main process** (windows, files, menus, storage), which upstream writes against Electron. The workbench reaches the
main process only through one object, `window.vscode`, and a small binary RPC protocol.

Tenacity keeps the workbench and replaces what is behind that line. The main process is Rust on Tauri, and it speaks
the same protocol with the same names, so the workbench hardly notices. Two rules follow from this:

- **Rust matches upstream exactly**: same channel names, method names, argument shapes and error names.
- **Every difference is written down** in [`WORKAROUNDS.md`](WORKAROUNDS.md). `W14`, `W51` and so on refer to its rows.

## Processes

```mermaid
flowchart LR
  subgraph app["Tenacity.app"]
    main["Main process<br/>Rust, Tauri 2"]
    w["Workbench<br/>TypeScript in WKWebView<br/>one per window"]
  end
  eh["Extension host<br/>Node, one or more per window"]
  sp["Shared process<br/>Node, one"]
  pty["Pty host<br/>Node + node-pty, one"]
  ls["Language servers<br/>ruff, ty, rust-analyzer, clangd"]
  sh["Your shells"]
  vsx["open-vsx.org"]
  w <-- "RPC over Tauri IPC" --> main
  main <-- "Unix socket" --> eh
  main <-- "Unix socket" --> sp
  main <-- "Unix socket" --> pty
  eh --> ls
  pty --> sh
  sp --> vsx
```

| process | what it does | started by |
|---|---|---|
| **Main** | windows, menus, dialogs, files, storage, secrets, updates; starts and connects everything else | you |
| **Workbench** | the user interface: upstream code minus the removed features | `windows.rs` `open_window_with` |
| **Extension host** | runs extensions. They are JavaScript, so this has to be Node | `services/extension_host_starter.rs` |
| **Shared process** | installs, updates and scans extensions | `services/shared_process.rs` |
| **Pty host** | runs terminals | `services/pty_host.rs` |

Node is the copy bundled in the app; variables that could make it load foreign code are removed first
(`services/node.rs`). Rust paths in this document are relative to `src-tauri/src`.

## What happens at startup

1. `lib.rs` `run` finds the app files, reads `product.json`, and prepares the user data folder, the log folder and the
   local webview server.
2. It tries to claim a socket in the user data folder. If another Tenacity already holds it, this one hands over its
   command line and exits (`launch.rs`). That is why `tenacity <folder>` reaches the running app.
3. It opens a window for each folder of the last session, or only for what the command line names.
4. Each window loads the workbench page over `vscode-file://`. Before any page script runs, Tauri injects
   `preload/preload.js`, which creates `window.vscode`.
5. The workbench asks for `vscode:windowConfig`: paths, product, profile, folder, theme (`window_config.rs`).
6. It says `vscode:hello`. Rust creates a `ChannelServer` for the window and registers every service on it
   (`ipc.rs` `vscode_hello`). From here on everything is RPC. A window reload repeats steps 4 to 6.

## How a call travels

The workbench reads a file, for example:

```mermaid
sequenceDiagram
  participant W as Workbench (TypeScript)
  participant P as preload.js
  participant I as ipc.rs
  participant S as ChannelServer (vscode-ipc)
  participant F as services/files.rs
  W->>P: ipcRenderer.send('vscode:message', bytes)
  P->>I: invoke('vscode_message', bytes), one at a time
  I->>S: handle(bytes)
  S->>F: call("localFilesystem", "readFile", args)
  F-->>S: value, or an error with upstream's name
  S-->>P: reply bytes over the window's Tauri Channel
  P-->>W: 'vscode:message' event
```

- **The preload sends one frame at a time.** Tauri calls can overtake each other, and a cancel must not arrive before
  its call (W5).
- **`vscode_message` runs on the main thread.** A service that blocks there freezes every window, so slow work goes
  through `spawn_blocking`.
- **Cancelling aborts the Rust future.** Reloading or closing a window drops its `ChannelServer`, which aborts all of its
  calls and event subscriptions.
- **Error names matter.** The workbench tells "file not found" from "no permission" by the name, for example
  `EntryNotFound (FileSystemError)`.
- **A missing method fails loudly** with `NotImplemented`, never with a made-up value.

The protocol is `crates/vscode-ipc`, a byte-exact port of `src/vs/base/parts/ipc/common/ipc.ts`: `value.rs` encodes
values, `message.rs` frames requests and replies, `server.rs` has `ChannelServer` and the `ServerChannel` trait that
every service implements.

### `window.vscode`

| member | in Tenacity |
|---|---|
| `ipcRenderer` `vscode:hello`, `vscode:message` | the RPC above |
| other `ipcRenderer.send` / `invoke` of `vscode:*` | a few named messages with JSON arguments (`vscode_send`, `vscode_invoke` in `ipc.rs`) |
| events from main (`vscode:openFiles`, …) | JSON `{channel, args}` on the same Tauri `Channel` |
| `ipcMessagePort.acquire` | a pipe to a Node process, see below |
| `webFrame.setZoomLevel(l)` | `webview.setZoom(1.2^l)` |
| `webUtils.getPathForFile` | always `''`: WebKit doesn't expose the path of a dropped file |
| `process.*` | fixed values from Rust, without `versions.electron`, so the workbench knows it is native but not Electron |

## Talking to the Node processes

Upstream gives the window a direct pipe (a `MessagePort`) to the extension host and the shared process. Tauri can't
pass a pipe to another process, so Rust carries the bytes (`services/message_port.rs`, W50):

1. The workbench calls `ipcMessagePort.acquire` with a one-time id. The preload makes a `MessageChannel`, keeps one end
   and gives the workbench the other.
2. Rust opens a Unix socket in a folder only the user can read, and sends its path to the Node process.
3. Node connects, and `ipc.tenacityPort.ts` makes the socket look like Electron's port.

Rust never looks inside the messages: each is a 4-byte length and a payload. The pty host has the same kind of port, but
its other end is Rust, not the window: Rust forwards the `localPty` channel over it (W48).

If the shared process or the pty host crashes, Rust restarts it, up to a limit.

## Windows, folders and unsaved edits

- **One registry.** `windows.rs` `Windows` knows each window's id, folder, event channel and RPC server.
- **Folders arrive five ways:** the command line and a second launch (both `launch.rs`), macOS
  open events from Finder, the Dock and `open` (`services/open_files.rs`), the menu, and the workbench. Each path from
  outside is normalized first. A workspace's id and backup folder are hashes of its path, so `/a` and `/a/` would
  otherwise be two workspaces with separate tabs, trust and unsaved edits.
- **Closing asks the workbench first.** Rust sends `vscode:onBeforeUnload`, which may refuse (Cancel in a save prompt),
  then `vscode:onWillUnload`, so the window can save its state (`services/lifecycle.rs`). Closing, reloading and quitting
  all go through this, including Quit in the Dock (W58).
- **The session** is the list of open folders in `windows.json`, written on focus changes, window close and quit (W51).
- **The title bar** is drawn by the workbench; Tauri's drag script moves and zooms the window (W80).

## Webviews

Markdown previews, extension pages and notebook output run in frames that need a service worker, and WebKit runs those
only on `http(s)`. So `webview_server.rs` serves three fixed files on `127.0.0.1`, and each webview gets its own origin,
`http://<id>.localhost:<port>`. WebKit's gaps in service worker support are worked around in the page itself (W14, W78).

## Security model

Extensions run with your full user rights, as in VS Code. What Tenacity protects is everything short of that: web
content, links from other apps, other local programs, and folders you haven't trusted.

| boundary | protection | where |
|---|---|---|
| a page reaching native code | a window or frame can load only our own two pages or a webview; any other navigation and `window.open` are refused | `lib.rs` `on_navigation`, W57 |
| `vscode-file://` | serves only the app, the extensions folder, and global and workspace storage; `..` is resolved first | `protocol.rs` |
| Tauri permissions | only what the workbench uses; a new permission needs a row in WORKAROUNDS | `src-tauri/capabilities/workbench.json` |
| the webview server | a random token in the URL, an exact `Host` check (stops DNS rebinding), three files, nothing else | `webview_server.rs` |
| RPC frames from the page | a nesting limit, so a crafted frame can't overflow the stack and crash the main process | `crates/vscode-ipc`, W54 |
| pipes to the Node processes | sockets in a folder with mode `0700` | `services/message_port.rs` |
| `tenacity://` links | opening a file through a link always asks first | `services/url.rs` |
| child processes | arguments as a list. The one shell string (installing the `tenacity` command) refuses paths with quotes or backslashes | `services/*`, W44 |
| secrets | AES-256-GCM with a key in the macOS Keychain | `services/encryption.rs`, W69 |
| extension downloads | the signature must match Open VSX's key | `extensionSignatureVerificationService.ts`, W77 |
| updates | https only, signed; switched off until a release server exists | `services/update.rs`, W68 |
| untrusted folders | Restricted Mode: language servers, tasks and debugging stay off | workbench |

To report a problem, see [`SECURITY.md`](../SECURITY.md).

## Services: upstream to Rust

Each service is registered in `ipc.rs` `vscode_hello` under its upstream channel name. The upstream files are deleted
here; read them in the first commit with `git show 9e39aa22:src/vs/<path>`. To add one, follow
[`src-tauri/src/services/README.md`](../src-tauri/src/services/README.md).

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

Not channels: `ipc.rs` (the hub), `windows.rs` (the window registry, opening windows), `session.rs` (what the next start
remembers), `launch.rs` (the command line, single instance), `macos.rs` (AppKit hooks), `protocol.rs`, `webview_server.rs`, `shell_env.rs` (macOS gives apps no
shell environment, so this asks your login shell), `services/lifecycle.rs`, `services/open_files.rs`,
`services/message_port.rs`, `services/shared_process.rs` and `services/node.rs`.

## Where things are on disk

| what | released app | debug build |
|---|---|---|
| app files (`out/`, `extensions/`, `node_modules/`) | `Tenacity.app/Contents/Resources/app` | the repo checkout |
| Node; Ruff and ty | `Contents/Resources/node`; `Contents/Resources/tools` | Homebrew's Node 24; `.build/tools` |
| user data: settings, storage, backups, logs, sockets | `~/Library/Application Support/Tenacity` | `~/Library/Application Support/tenacity-dev` |
| installed extensions | `~/.tenacity/extensions` | `~/.tenacity-dev/extensions` |
| storage shared by all windows | `~/.tenacity-shared` | the same |

## TypeScript layers

`src/vs` keeps upstream's layers, and `pnpm run valid-layers-check` enforces them: `common` (plain TypeScript), `browser`
(web APIs), `node` (Node APIs), `electron-browser` (the desktop workbench: web APIs plus `window.vscode`) and
`electron-utility` (the shared process). The last two keep their upstream names although Electron is gone;
`electron-main` no longer exists.
