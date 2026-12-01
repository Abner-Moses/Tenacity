# Tenacity porting plan

**Status: DRAFT, waiting for owner approval.** No porting code is written until this is approved.

## 1. Goal and definition of "done"

An app built from this repo that:
- shows the **real VS Code desktop workbench** (title bar, activity bar, editors, panels, settings
  UI, command palette) and behaves the same way: same keybindings, same settings, same storage
  layout,
- runs **unmodified VS Code extensions** in a Node extension host (language servers, debuggers,
  git, terminal, webviews),
- ships **no Electron and no Chromium**: the OS webview through Tauri 2, plus a bundled Node runtime,
- passes a growing share of upstream's smoke tests (`test/smoke`), driven through Playwright or
  WebDriver against the Tauri app.

## 2. Options considered

| | A. Electron-API shim (**recommended**) | B. Web workbench + local server | C. Rewrite main process in Rust |
|---|---|---|---|
| idea | Keep upstream electron-main and the desktop workbench. Implement the `electron` module (Node side) and `window.vscode` (renderer side) on top of Tauri. | Run upstream `vs/server` (the REH/code-server style server) as a Node sidecar. Load the **web** workbench in a Tauri window. | Port the 34k LOC of electron-main to Rust Tauri commands. |
| fidelity | **Highest.** The desktop workbench with every native feature (native menus, dialogs, multiple windows, backups, hot exit, profiles). | Medium. Web workbench: files show as `vscode-remote://`, a remote indicator appears, desktop-only features are missing. | High in theory, but a huge surface to re-implement and keep in sync. |
| upstream edits | Close to zero. Shims live outside `src/`. | Close to zero. | Massive, and permanent drift. |
| upstream upgrades | Re-run the inventory script and fill the gaps. | Easy. | Painful on every release. |
| time to first window | ~1–2 weeks | ~2–3 days | months |
| Rust involvement | Host and native modules. Main-process services can move to Rust one at a time later. | Host only | Everything |

**Recommendation: A**, built in stages. Option B is a quick way to prove the WebKit side works,
and is available as a 2–3 day fallback milestone if you want something visible sooner. Its
compatibility lessons carry over to A. C becomes possible later, one service at a time, once A
works (Phase 5).

## 3. Target architecture (option A)

```
┌──────────────────────────── Tauri host (Rust, `tenacity` binary) ────────────────────────────┐
│ windows/webviews · native menus · dialogs · clipboard · screen · theme · keyring            │
│ protocols: vscode-file:// vscode-webview:// vscode-remote-resource://  (+ loopback HTTP for  │
│            webview service workers on WebKit)                                               │
│ Port broker (emulated MessagePorts) · Host bridge server (Unix socket / named pipe)         │
└──────▲──────────────────────────────▲──────────────────────────────────────▲─────────────────┘
       │ Tauri IPC (invoke + Channel,  │ host bridge (framed msgpack)         │ port broker
       │ binary payloads)              │                                      │ (stream per port)
┌──────┴─────────────┐        ┌────────┴───────────────────────────┐   ┌──────┴────────────────────┐
│ Renderer (webview) │        │ Node main sidecar                  │   │ Node utility processes    │
│ upstream desktop   │        │ upstream out/main.js, unmodified   │──▶│ shared process, ext host, │
│ workbench          │        │ require('electron') → electron-shim│   │ pty host, file watcher,   │
│ + tenacity/preload │        │                                    │   │ agent host (parentPort    │
│   (window.vscode)  │        │                                    │   │ polyfill)                 │
└────────────────────┘        └────────────────────────────────────┘   └───────────────────────────┘
```

### 3.1 Tauri host (`tenacity/host`, Rust)
- Starts first and spawns the bundled Node with `out/main.js`, adding `--import` for the shim loader.
- Serves a **host bridge**: request/response plus events over a local socket. Each Electron object
  (BrowserWindow, Menu, Tray, …) has a numeric id. The shim sends `{op:"BrowserWindow.create",
  args}` and the host replies.
- Window management: a 1:1 mapping from Electron `BrowserWindow` to a Tauri `WebviewWindow`.
  Events (`focus`, `blur`, `maximize`, `enter-full-screen`, `close` with veto, `resize`, `move`)
  are forwarded to Node.
- Protocol handlers in Rust. `vscode-file` reads straight from disk with the same allowed-roots
  check as upstream (`protocolMainService.ts`). Upstream's Node-side `validRoots` set is mirrored
  through the bridge.
- Renderer IPC: one Tauri command, `ipc_send(channel, args, binary?)`, plus one `Channel` per
  window for main→renderer messages. `vscode:message` payloads stay raw bytes end to end and are
  never JSON-encoded.

### 3.2 Electron shim (`tenacity/electron-shim`, TypeScript → ESM)
- Implements the **52 APIs in the inventory**, and only those. Each API has a status: *real*
  (backed by Tauri), *emulated* (Node-side logic), or *stub* (documented no-op with a plausible
  return value).
- Hooked in with a Node module-resolution hook (`module.register`), so `import … from 'electron'`
  resolves to the shim without editing upstream.
- `app.getPath`, `app.getLocale`, `app.getVersion`, … are emulated in Node. `safeStorage` →
  host keyring. `net.fetch` → undici. `utilityProcess.fork` → `child_process.fork(bundledNode)`
  plus a preloaded `parentPort` polyfill.

### 3.3 Renderer preload (`tenacity/preload`)
- Injected with Tauri `initialization_script` before any page script runs. It rebuilds
  upstream's `window.vscode` contract: `ipcRenderer` with the `vscode:` channel validation,
  `ipcMessagePort.acquire`, `webFrame.setZoomLevel` → `webview.set_zoom`,
  `webUtils.getPathForFile` → path lookup from Tauri drag-drop, `process` (with
  `versions.electron` **absent**), and `context.configuration()`.
- Same API, same semantics. Tested against upstream's `electronTypes.ts` interface.

### 3.4 Emulated MessagePorts
- For a port pair, the host makes two endpoints. The **renderer end** is a real DOM
  `MessageChannel`: `port1` is handed to VS Code exactly as the Electron preload does
  (`window.postMessage(nonce, '*', [port1])`), and preload code pumps `port2` ↔ a Tauri binary
  `Channel`. The **Node end** is a `MessagePortMain`-compatible EventEmitter
  (`postMessage`, `on('message')`, `start`, `close`) over a bridge stream.
- Transfer to utility processes: each port becomes a broker stream id. The child's `parentPort`
  polyfill turns ids back into port objects in `event.ports`.
- Performance target: within 1.5× of Electron's ext-host↔renderer round-trip latency. If we miss
  it, fall back to a direct loopback WebSocket per port. Upstream already has
  `PersistentProtocol` framing in `ipc.net.ts`.

### 3.5 Rust acceleration (`tenacity/native`, napi-rs) and what it buys
Honest expectations: most of the speed and memory gain comes from **dropping Chromium**
(smaller install, lower idle RAM). Rust replacements mainly remove the node-gyp/C++ toolchain
and give us one language for native code. Some of them also speed up hot paths:

| addon | Rust replacement | expected benefit |
|---|---|---|
| `@parcel/watcher` | `notify` + debouncer, same JS API | portability; similar speed |
| `@vscode/spdlog` | `tracing` + rolling file appender | build simplicity |
| `@vscode/sqlite3` | `rusqlite` (bundled) | build simplicity, faster startup reads |
| `node-pty` | `portable-pty` | Windows ConPTY robustness |
| `native-keymap` | `xkbcommon` / Win32 / TIS via Rust | build simplicity |
| ripgrep binary | in-process `grep`/`ignore` crates for quick-open file listing | **real latency win** (no spawn per query) |
| file search fuzzy scoring | optional `nucleo` behind a flag | **real win** on huge repos |
| `kerberos`, `native-is-elevated`, `policy-watcher`, `deviceid` | small Rust crates | build simplicity |

Every replacement keeps the **exact JS API** of the module it replaces, ships behind a setting
or environment flag, and has a benchmark in `tenacity/bench`.

## 4. Phases and exit criteria

**Phase 0: audit and plan (this document).** ✅ Upstream imported, audit written, CLAUDE.md
written. *Exit: owner approves.*

**Phase 1: toolchain and build (≈2–3 days)**
- Install Node 24, pnpm via corepack, and the WebKitGTK/X11/libsecret/krb5 dev packages.
- `tenacity/scripts/install.sh`: `ELECTRON_SKIP_BINARY_DOWNLOAD=1`, native modules rebuilt for
  Node 24 (override `nativeBuild`), `pnpm install`.
- `pnpm run compile` → `out/` builds cleanly. Run the upstream Node unit tests as a baseline.
- Scaffold the Tauri host crate. An empty window opens under `xvfb-run`.
- *Exit:* `out/` builds; `cargo build -p tenacity-host` works; CI workflow for both.

**Phase 2: first workbench window (≈1–2 weeks)**
- Host bridge, plus the shim for `app`, `BrowserWindow`, `ipcMain`, `protocol`, `session` (stub),
  `screen`, `nativeTheme`, and `dialog`.
- `vscode-file://` protocol. Preload `window.vscode`. `vscode:hello`/`vscode:message` RPC.
- `utilityProcess` emulation and MessagePorts. Shared process, then file watcher.
- *Exit:* workbench renders, opens a folder, edits and saves a file, reload works, window state
  persists. Screenshot proof.

**Phase 3: core desktop parity (≈2–3 weeks)**
- Extension host (MessagePort to renderer). Built-in extensions activate: TypeScript, JSON, git,
  markdown.
- Pty host and integrated terminal. Search (ripgrep). Native menus and context menus.
  Dialogs. Clipboard. Keyring-backed secret storage.
- Webviews (`vscode-webview` plus the loopback HTTP fallback on WebKit): markdown preview,
  release notes, extension details.
- Multiple windows, auxiliary (floating) editor windows, hot exit, backups, single instance,
  CLI `tenacity <path>` (`code` CLI equivalent), `open-file`/`open-url`.
- *Exit:* a scripted parity checklist passes (open/edit/search/terminal/debug a Node app/install a
  VSIX/git commit), plus the smoke-test subset that drives the app.

**Phase 4: polish and packaging (≈1–2 weeks)**
- Custom title bar and window controls per OS, macOS traffic lights, zoom, fullscreen, theme
  colours on window chrome, drag-drop of files, accessibility (screen-reader mode).
- `tauri build` packaging (AppImage/deb, dmg, msi/nsis). Bundled Node. Product identity
  (`product.json`) → Tenacity name, icons and data folder (`.tenacity`). Uses Open VSX as the
  marketplace (the Microsoft marketplace terms forbid non-Microsoft products).
- Updater (`tauri-plugin-updater`).

**Phase 5: Rust acceleration (ongoing)**
- napi-rs replacements in the order: watcher, sqlite, spdlog, keymap, pty, then in-process search.
  Benchmarks for each.
- Optionally move pure main-process services (protocol serving, window state, backups) into Rust
  when profiling shows a benefit.
- Deferred features: integrated browser (`browserView`, Tauri multi-webview), web content
  extractor, GPU/process explorer details, crash reporter.

## 5. Risks

| risk | impact | mitigation |
|---|---|---|
| WebKit service-worker limits for webviews | extension webviews break on macOS/Linux | loopback HTTP origin (as the web build does). Validate early in Phase 3. |
| MessagePort emulation throughput | slow extension host and terminal | binary Channels end to end. Fallback: direct loopback WebSocket per port. |
| WebKitGTK rendering/perf gaps vs Chromium | jank on Linux | Profile early. Keep features behind capability checks. Windows (WebView2) is closest to upstream. |
| Upstream churn (daily commits) | shim gaps | Inventory script in CI fails on new Electron APIs. Rebase onto upstream regularly. |
| Accelerators captured by WebKitGTK | missing shortcuts | Route through native menu accelerators where needed. |
| Licensing/branding | must not ship "Visual Studio Code" marks or the MS marketplace | Use Code-OSS (MIT) only. Rebrand. Use Open VSX. |

## 6. Decisions needed from you (owner)

1. **Approve option A** (Electron-API shim + Node sidecar + Tauri host)?
2. **Primary dev/test OS:** this cloud container is Linux (WebKitGTK). OK to treat Linux as the
   first target and verify macOS/Windows later through CI?
3. **Upstream handling:** I imported upstream as a single squashed snapshot commit (no 100k-commit
   history), with the SHA in `tenacity/UPSTREAM`. Upgrades come as new snapshot commits from a sync
   script. OK, or do you want the full fork history?
4. **Branding now or later:** rename product identity (name, icons, data folder) in Phase 4 as
   planned, or right away?
5. **`vs/sessions` (Agents window) and Copilot/chat agent host:** in scope for the first
   milestone, or later?
6. Want the **option B quick demo** (web workbench in Tauri in a few days) before starting A?
