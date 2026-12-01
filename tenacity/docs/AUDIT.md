# Audit: where Code - OSS depends on Electron

Upstream: `microsoft/vscode@4027af6` (1.150.0, Electron 43.8.13, Node 24.22.3). Machine-generated
detail is in [`electron-api-inventory.md`](./electron-api-inventory.md). This document holds the
findings that come from reading the code.

## 1. Headline findings

1. **The Electron surface is small and well isolated.** Only **57 non-test files** import `electron`,
   and they use **52 distinct APIs**. VS Code's layering rules (`common`, `browser`, `node`,
   `electron-main`, `electron-browser`, `electron-utility`) are enforced by `valid-layers-check`, so
   Electron code is confined to known folders.

   | layer | files | LOC | runs in |
   |---|---:|---:|---|
   | common | 2,439 | 623k | anywhere |
   | browser | 4,164 | 1,474k | any DOM (renderer) |
   | node | 1,870 | 390k | Node (main, utility processes, extension host) |
   | electron-main | 114 | 34k | Electron main process |
   | electron-browser | 320 | 67k | sandboxed Electron renderer |
   | electron-utility | 12 | 1.3k | Electron utility processes |

   Electron-specific code is about 4% of the codebase. About 96% (common, browser, node) is plain
   web code or plain Node code, and runs unchanged under Tauri plus Node.

2. **The renderer never imports Electron.** The workbench window runs with `sandbox: true`. Its
   only link to Electron is the `window.vscode` object that
   `src/vs/base/parts/sandbox/electron-browser/preload.ts` (256 lines) creates through
   `contextBridge`. That object has `ipcRenderer` (`send`, `invoke`, `on`, `once`, `removeListener`),
   `ipcMessagePort.acquire`, `webFrame.setZoomLevel`, `webUtils.getPathForFile`, a fake `process`
   (`platform`, `arch`, `env`, `versions`, `cwd`, `shellEnv`, `getProcessMemoryInfo`, `on`), and
   `context.configuration()`. **If we provide the same object, all 320 `electron-browser` files and
   the whole `browser` layer run without changes.** This is the most important finding in the audit.

3. **Main↔renderer traffic is almost all one generic RPC.** The renderer sends `vscode:hello`, and
   then all service calls go as binary frames over `vscode:message` and `vscode:disconnect`
   (`base/parts/ipc/common/ipc.electron.ts`). 23 services are exposed this way (nativeHost, storage,
   menubar, workspaces, …). Besides that there are only **8 named main-side handlers** and about
   **40 named push events** from main to the renderer (full list in the inventory).
   - `sendSync` appears only in the integrated-browser preload (`preload-browserView.ts`), which we
     can defer. **The core workbench uses no synchronous IPC.** That matters, because Tauri has no
     sync IPC.

4. **MessagePorts are the hard part of the IPC.** The extension host, pty host, shared process and
   agent host each talk **directly** to the renderer over a `MessagePort`. Main makes the pair with
   `MessageChannelMain` and sends one end through `webContents.postMessage`. The preload then
   hands it to the page with `window.postMessage(nonce, '*', [port])`
   (`base/parts/ipc/electron-main/ipc.mp.ts`, `electron-browser/ipc.mp.ts`). Utility processes
   receive ports through `process.parentPort` (`base/parts/ipc/node/ipc.mp.ts`). Tauri has no
   cross-process MessagePort, so we have to emulate it (see PLAN §3.4).

5. **Process model.** Electron `utilityProcess.fork` is used for: shared process
   (`code/electron-utility/sharedProcess`), extension host (one per window), pty host, file watcher,
   agent host, local transcription, and generic "utility process workers". All of them are Node
   programs. The only Electron-specific behaviour is `process.parentPort` and port transfer, and
   the child side checks for it with `isUtilityProcess(process)`. So all of these can run on a
   bundled Node 24 behind a small `parentPort` polyfill.

6. **Custom protocols** (registered in `src/mainImpl.ts` and `platform/protocol/electron-main`):
   - `vscode-file://vscode-app/<path>`: serves the app's own files to the renderer. Restricted to
     allowed roots by `protocolMainService.ts`.
   - `vscode-webview://<id>/…`: extension webviews (iframes). Needs `allowServiceWorkers`.
   - `vscode-remote-resource:`, `vscode-managed-remote-resource:`: remote resources.
   - `file:`: intercepted and blocked in the renderer.
   All are flagged `secure + standard + supportFetchAPI + corsEnabled`.

7. **Native Node addons** (all built for the Electron ABI via `package.json#nativeBuild`):
   `@parcel/watcher` (file watching), `@vscode/spdlog` (logging), `@vscode/sqlite3` (state DB),
   `node-pty` (terminal), `native-keymap` (keyboard layout), `@vscode/ripgrep-universal` (search,
   already Rust as a binary), `kerberos`, `native-is-elevated`, `@vscode/policy-watcher`,
   `@vscode/deviceid`, `@vscode/fs-copyfile`, `@vscode/native-watchdog`, `@vscode/sudo-prompt`,
   plus Windows-only ones (`windows-mutex`, `windows-process-tree`, `windows-registry`). These are
   the natural places for Rust replacements.

## 2. Electron-main code by subsystem

41 `platform/*/electron-main` folders plus `code/electron-main`. The main process is plain Node
logic that calls Electron at the edges. The table shows what each subsystem needs from the host.

| subsystem | Electron APIs used | Tauri / Rust equivalent | difficulty |
|---|---|---|---|
| app lifecycle (`mainImpl.ts`, `code/electron-main/*`, `lifecycleMainService`) | `app` events (`ready`, `before-quit`, `will-quit`, `window-all-closed`, `open-file`, `open-url`, `second-instance`), `app.getPath`, `requestSingleInstanceLock`, `setAppLogsPath` | Tauri `RunEvent`s, `tauri-plugin-single-instance`, `tauri-plugin-deep-link`, `dirs` crate | M |
| windows (`windowImpl.ts`, `windows*.ts`, `auxiliaryWindow*`) | `BrowserWindow`: ~50 methods (bounds, state, fullscreen, title, represented file, `setTitleBarOverlay`, `setWindowButtonPosition`, `setTouchBar`, `capturePage`, …), `webContents` events | `WebviewWindow` + window APIs, `set_zoom`, `with_webview` for native handles | **L** |
| menus (`menubar.ts`, `contextmenu.ts`) | `Menu`, `MenuItem`, roles, accelerators, `Menu.setApplicationMenu`, `popup` | Tauri `menu` module (`Menu`, `Submenu`, `PredefinedMenuItem`, `popup`) | M |
| dialogs (`dialogMainService.ts`) | `dialog.showOpen/Save/MessageBox` | `tauri-plugin-dialog` / `rfd` | S |
| native host (`nativeHostMainService.ts`, ~100 methods) | clipboard, shell (`openExternal`, `trashItem`, `showItemInFolder`), screen, `systemPreferences`, `nativeTheme`, `powerMonitor`, `contentTracing`, `desktopCapturer` | `arboard`, `opener`/`open`, `trash` crate, Tauri monitor API, `dark-light`, stubs where nothing equivalent exists | **L** (mostly mechanical) |
| protocols (`protocolMainService.ts`, `webviewProtocolProvider.ts`) | `protocol.handle`, `registerSchemesAsPrivileged` | `register_asynchronous_uri_scheme_protocol` | M (WebKit caveats, §4) |
| IPC (`base/parts/ipc/electron-main`) | `ipcMain`, `WebContents.send`, `MessageChannelMain` | Tauri commands + `Channel` (binary), host-brokered ports | **L** (core) |
| utility processes (`utilityProcess.ts`) | `utilityProcess.fork`, `MessageChannelMain` | `child_process.fork` with bundled Node + `parentPort` polyfill | M |
| encryption (`encryptionMainService.ts`) | `safeStorage` | `keyring` crate (Keychain / libsecret / DPAPI) | S |
| storage, backup, workspaces, userDataProfile | almost none (plain Node + sqlite) | no change; sqlite rebuilt for Node | S |
| update (`updateService.*`) | `autoUpdater`, `app` | `tauri-plugin-updater`, disabled at first | M, deferred |
| auth/proxy (`auth.ts`, `request/electron-utility`) | `app.on('login')`, `net` (Chromium net stack, system proxy) | Node `undici` + `@vscode/proxy-agent` (already used by the extension host) | M |
| webContentExtractor, browserView (integrated browser) | hidden `BrowserWindow`, `WebContentsView`, `session` | Tauri multi-webview (unstable feature) | L, **deferred** |
| gpu, profiling, diagnostics, crashReporter, contentTracing | Chromium internals | stub / report "not available" | S |
| theme (`themeMainServiceImpl.ts`) | `nativeTheme`, `systemPreferences` | Tauri `Theme`, window background colour | S |
| keyboardLayout | `native-keymap` addon | keep addon (Node build) → later Rust | S |
| globalKeybindings | `globalShortcut` | `tauri-plugin-global-shortcut` | S |
| url handling | `app.setAsDefaultProtocolClient`, `open-url` | `tauri-plugin-deep-link` | S |
| `workbench/api/node/proxyResolver.ts` (ext host) | optional `require('electron')` for `net` | shim returns undefined → upstream falls back to Node | S |

## 3. How the renderer bootstraps (desktop)

`out/vs/code/electron-browser/workbench/workbench.html` → `workbench.js`:
1. Preload has already run and exposed `window.vscode`.
2. `ipcRenderer.invoke('vscode:<windowConfigChannel>')` fetches `INativeWindowConfiguration`
   (window id, user env, paths, NLS config, zoom, colour theme for splash).
3. CSS and the NLS bundle load over `vscode-file://`. ESM modules load with `<script type=module>`
   and import maps.
4. `workbench.desktop.main.js` → `DesktopMain` → connects `ElectronIPCMainProcessService`
   (`vscode:hello`), acquires a shared-process port, creates services, renders.

The splash (`partsSplash.ts`) and the window config channel are the first things to get working.

## 4. Webview engine compatibility (Tauri ≠ Chromium)

Tauri uses WebView2 (Chromium) on Windows, WKWebView on macOS and WebKitGTK on Linux
(apt: 2.52.6 on Ubuntu 24.04).

| concern | finding | mitigation |
|---|---|---|
| `EditContext` API (Chromium-only) | Editor checks for it: `editContextSupported: typeof EditContext === 'function'` (`editorConfiguration.ts:155`). Falls back to the textarea input. | None needed. |
| Platform detection | `platform.ts` treats `window.vscode.process` as "native" and checks `versions.electron` to detect an Electron renderer. | Preload sets `process.versions` **without** `electron`, so `isElectron` is false but `isNative` is true. Audit the callers of `isElectron` (§6). |
| Trusted Types | Used in 23 files through `createTrustedTypesPolicy`, which returns `undefined` when TT is missing. | Works without TT (no enforcement on WebKit). |
| `requestIdleCallback` | Older WebKit lacks it. VS Code already ships a fallback (`runWhenGlobalIdle` checks). | Check during smoke tests. |
| Service workers in `vscode-webview://` | Electron allows SW on the custom scheme. **WebKit does not register service workers on custom schemes.** | Serve webview content from a token-protected loopback HTTP origin in the host (as the web build's `webviewExternalEndpoint` does). Main risk to check in Phase 1. |
| `webUtils.getPathForFile` (paths of dropped files) | Not available in WebKit. | Use Tauri's native drag-drop events (which include paths) and correlate them with the DOM `drop`. |
| WebGL terminal renderer | xterm WebGL addon works on WebKit and falls back to DOM. | None needed. |
| Custom scheme form on Windows | WebView2 maps custom schemes to `http://<scheme>.localhost`. | Host rewrites; `FileAccess` URIs stay logical. |
| Ctrl/Cmd shortcuts eaten by the webview (WebKitGTK) | Some accelerators are captured before the page sees them. | Test each one; native menu accelerators send `vscode:runKeybinding`. |

## 5. Build pipeline findings

- `package.json#nativeBuild` sets `runtime=electron, target=43.8.13`. Native modules have to be
  rebuilt with `runtime=node, target=24.22.3`.
- Upstream has `pnpm-workspace.yaml` and `packageManager: pnpm@12.16.0`.
- `pnpm run compile` / `transpile-client` produce `out/` with no Electron needed. `pnpm run electron`
  (`build/lib/electron.ts`) downloads Electron. **We never run it.**
- `gulp vscode-<platform>` packaging is Electron-specific (it repacks the Electron app bundle). We
  replace it with `tauri build` plus a resource-staging script.
- Node 24 is required. The container has Node 22.

## 6. Open questions to resolve in Phase 1

- Every caller of `isElectron` / `isElectronRenderer`: which ones gate things we *do* support?
- `vs/sessions` (the new Agents window) and the `agentHost`: port with the rest, or keep behind a
  flag? (It uses its own preload and window types.)
- Throughput of brokered MessagePorts for the extension host. Measure against Electron.
