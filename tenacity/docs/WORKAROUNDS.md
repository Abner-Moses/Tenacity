# Workarounds and extra scripts log

The owner asked for a complete list of every logic workaround and extra script made during the
port. Add an entry **when you make the change**. Status values: `done`, `planned`, `dropped`.

## Extra scripts

| # | script | purpose | status |
|---|---|---|---|
| S1 | `tenacity/scripts/audit-electron-usage.mjs` | Scans upstream `src/` and writes `docs/electron-api-inventory.md`: Electron APIs per file, IPC channels, protocol handlers, process forks, native addons. Run it after each upstream bump to find new shim gaps. | done |
| S2 | `tenacity/scripts/install.sh` | Install deps without Electron (`ELECTRON_SKIP_BINARY_DOWNLOAD=1`) and rebuild native addons for Node 24 instead of Electron 43. | planned |
| S3 | `tenacity/scripts/sync-upstream.sh` | Import a new upstream snapshot, update `tenacity/UPSTREAM`, re-run S1, check `tenacity/patches`. | planned |
| S4 | `tenacity/scripts/stage-resources.mjs` | Copy `out/`, built-in extensions, `node_modules` (production) and the Node runtime into the Tauri bundle resources (replaces upstream's Electron-specific gulp packaging). | planned |

## Logic workarounds

| # | area | problem | workaround | upstream files touched | status |
|---|---|---|---|---|---|
| W1 | repo | Pushing the full 100k-commit history of microsoft/vscode is impractical here | Imported a squashed snapshot; SHA in `tenacity/UPSTREAM` | none | done |
| W1b | repo | Upstream stores 2 Copilot simulation-test fixtures (`extensions/copilot/test/simulation/cache/*.sqlite`) in Git LFS. A source snapshot only has the pointer files, and GitHub's LFS pre-push check rejects them. | Left those 2 files out of the snapshot (documented in the import commit). They are only used by Copilot simulation tests. `test/monaco/dist/core.html` is gitignored upstream but tracked, so it was force-added. | none | done |
| W2 | platform detection | `platform.ts` sets `isElectron` from `process.versions.electron` | preload exposes `process.versions` without `electron`, so `isNative` is true and `isElectron` is false | none (pending audit of `isElectron` callers) | planned |
| W3 | module resolution | upstream main/utility code does `import … from 'electron'` | Node `module.register` resolve hook maps `electron` → `tenacity/electron-shim` | none | planned |
| W4 | IPC | Tauri has no MessagePort transfer between processes | host-brokered port pairs; DOM `MessageChannel` pumped over a Tauri binary `Channel` in the renderer, `MessagePortMain`-like emitter in Node | none | planned |
| W5 | processes | `utilityProcess.fork` and `process.parentPort` are Electron-only | `child_process.fork` of the bundled Node plus a `parentPort` polyfill preloaded with `--import` | none | planned |
| W6 | webviews | WebKit does not register service workers on custom schemes | serve `vscode-webview` content from a token-protected loopback HTTP origin | TBD | planned |
| W7 | drag & drop | `webUtils.getPathForFile` is not available outside Electron | correlate DOM drop events with Tauri native drag-drop paths | none | planned |
| W8 | native addons | `package.json#nativeBuild` targets the Electron 43 ABI | override to the Node 24 runtime at install time (S2) | none | planned |
| W9 | sync IPC | `ipcRenderer.sendSync` (integrated-browser preload only) has no Tauri equivalent | integrated browser deferred; later via a blocking XHR to the host protocol if needed | none | planned |
| W10 | Chromium-only main APIs (`contentTracing`, `crashReporter`, `desktopCapturer`, GPU info) | no Tauri equivalent | documented stubs in the shim that return empty or "unsupported" values | none | planned |
