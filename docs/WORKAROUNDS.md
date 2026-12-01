# Workarounds and helper scripts

The owner asked for a complete list. **Add a row in the same commit as the change.**
Status: `done`, `planned` (decided, not built), `dropped`.

## Helper scripts

| # | script | what it does | status |
|---|---|---|---|
| S1 | `scripts/audit-electron-usage.mjs` | Scans `src/` and writes `docs/electron-api-inventory.md`: Electron APIs per file, IPC channels, protocol handlers, process forks, native addons. The list must shrink to zero by the end of the port. | done |
| S2 | `scripts/install.mjs` | Not needed: the `.pnpmfile.mjs` override (W16) does the job. | dropped |
| S3 | `scripts/stage-resources.mjs` | Copy `out/`, built-in extensions, production `node_modules`, Node and Ruff/ty binaries into the app bundle (PLAN step 11). | planned |
| S4 | `scripts/fetch-python-tools.mjs` | Download pinned Ruff/ty release binaries and check their `.sha256` (PLAN step 9). | planned |

## Workarounds

| # | area | problem | workaround | where | status |
|---|---|---|---|---|---|
| W1 | repo | A full fork history of microsoft/vscode isn't wanted | One clean initial commit; the code is treated as ours | git | done |
| W2 | repo | Upstream keeps 2 Copilot simulation-test fixtures in Git LFS; their objects aren't available, and GitHub rejects the pointers on push | Not imported (they're removed with Copilot anyway). `test/monaco/dist/core.html` is gitignored upstream but tracked, so it was force-added | git | done |
| W3 | platform detection | `platform.ts` sets `isElectron` from `process.versions.electron` | The preload reports `versions` without `electron`, so the workbench sees "native, not Electron" | `preload/preload.js`, `src-tauri/src/lib.rs` (`boot_info`) | done |
| W4 | IPC | Electron's `ipcRenderer` is gone | `window.vscode.ipcRenderer` maps `vscode:hello`/`vscode:message` to Tauri commands; replies come back as raw bytes over a Tauri `Channel` | `preload/preload.js`, `src-tauri/src/ipc.rs` | done |
| W5 | IPC ordering | Tauri invokes can overtake each other, and RPC frames must arrive in order (e.g. cancel after call) | The preload sends through a promise queue, one frame at a time. Batch frames if it's ever too slow | `preload/preload.js` | done |
| W6 | security | Tauri treats `vscode-file://` as a remote origin and blocks IPC from it | A capability allows `vscode-file://*` explicitly | `src-tauri/capabilities/workbench.json` | done |
| W7 | Tauri API in page | The preload needs Tauri's `invoke`/`Channel` before any page script runs | `app.withGlobalTauri: true`; the preload reads `window.__TAURI__.core` | `src-tauri/tauri.conf.json` | done |
| W8 | zoom | `webFrame.setZoomLevel` is Electron-only | `setZoom(1.2^level)`; Electron zoom levels are 20% steps | `preload/preload.js` | done |
| W9 | `vscode-file://` | Electron's `registerFileProtocol` + `validRoots` | Rust handler with the same lexical normalization and allowed-roots check, plus MIME + CORS headers (WKWebView needs them for module scripts and fonts) | `src-tauri/src/protocol.rs` | done |
| W10 | channel server | Upstream queues requests for channels that aren't registered yet (1 s timeout) | Rust registers every channel before the window connects and answers unknown channels with an error immediately | `crates/vscode-ipc/src/server.rs` | done |
| W11 | app root | No packaging yet | Dev builds read `out/` from the repo checkout; `TENACITY_APP_ROOT` overrides | `src-tauri/src/lib.rs` | done |
| W12 | MessagePorts | Tauri can't pass a pipe between processes | Rust brokers bytes: a DOM `MessageChannel` in the preload ↔ a Tauri binary channel ↔ a Unix socket to Node | PLAN step 7 | planned |
| W13 | helper processes | `utilityProcess` / `process.parentPort` are Electron-only | Extension host uses its existing named-pipe mode; shared process and pty host get a small `parentPort` polyfill | PLAN step 7 | planned |
| W14 | webviews | WebKit won't run service workers on custom schemes | Serve webviews from a token-protected loopback HTTP origin | PLAN step 8 | planned |
| W15 | drag & drop | `webUtils.getPathForFile` isn't available in WebKit | Use paths from Tauri's native drag-drop event (returns `''` until then) | `preload/preload.js` | planned |
| W16 | native addons | `package.json#nativeBuild` targets the Electron 43 ABI, and pnpm's `extraEnv` overrides any `npm_config_*` env vars, so env vars alone can't retarget it | `.pnpmfile.mjs` overrides `npm_config_runtime/target/disturl` to Node (`.nvmrc`). `nativeBuild` stays "electron" only because `build/lib/electron.ts` (Electron packaging, imported by every gulp run) reads it. Flip `nativeBuild` to node and drop the override when that file is stripped | `.pnpmfile.mjs` | done |
| W17 | shell env | macOS GUI apps don't inherit the login shell's environment | `vscode:fetchShellEnv` runs `$SHELL -ilc env` in Rust (as upstream's `shellEnv.ts` does in Node) | PLAN step 5 | planned |
| W18 | Chromium-only main APIs | `contentTracing`, `crashReporter`, `desktopCapturer`, GPU info have no equivalent | Dropped with the features that used them (process explorer, screenshot tool, …) | STRIPPED.md | planned |
| W19 | ext API compatibility | Third-party extensions may call `vscode.chat` / `vscode.lm` | Keep those namespaces as inert no-ops after removing AI | STRIPPED.md group 1 | planned |
