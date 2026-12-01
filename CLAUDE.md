# CLAUDE.md: Tenacity OSS

**Tenacity OSS** (by Continuum) is a barebones, essential IDE. It is the VS Code workbench
(from Code-OSS, MIT) with everything non-essential stripped out, running on **Tauri 2** instead
of Electron, with a **Rust main process**. Target: **macOS first**. Windows comes later. Linux is
out of scope for now, but avoid gratuitously macOS-only code.

Read these before changing anything:
- `docs/PLAN.md`: the numbered steps, what's done, and what's next. **Start here.**
- `docs/ARCHITECTURE.md`: how the pieces fit together and which upstream file each part replaces.
- `docs/STRIPPED.md`: the removal checklist. Tick items off as you remove them.
- `docs/AUDIT.md`: what the original codebase does with Electron, in plain terms.
- `docs/WORKAROUNDS.md`: **every** workaround and extra script. The owner wants this list.
  Update it in the same commit as the change.
- `docs/DECISIONS.md`: owner decisions. Don't re-litigate them.
- `docs/PYTHON.md`: the Python support design (Ruff + ty).

## How to work here (owner's rules)

1. **Strip, port, test. Nothing else.** No features nobody asked for, no "for later" code, no
   speculative abstractions. Use the *ponytail* skill (lazy senior dev: the smallest complete
   change) and Pragmatic Programmer habits: tracer bullets, DRY, small steps, each one verified.
2. **Rust-heavy, minimal Node.** Main-process work goes in Rust (`src-tauri`). Node runs only
   what must be JavaScript: the extension host, extension management (shared process) and, for
   now, the terminal backend.
3. **Strip means delete.** Remove the folder, then fix every compile error by deleting the
   dependent code. Don't hide features behind flags, and don't leave stubs with fake logic. The
   exception is an *extension API* namespace that third-party extensions may touch (`vscode.chat`,
   `vscode.lm`, …): keep its shape as an inert no-op so those extensions fail gracefully.
4. **Keep what stays identical.** Kept workbench features should behave exactly like VS Code. When
   Rust replaces a main-process service, keep the **same IPC channel name, method names,
   argument shapes and error names**, so the TypeScript workbench doesn't change.
5. **Feature-detect.** The webview is WKWebView (WebKit), not Chromium. Gate Chromium-only APIs
   on capability checks.
6. **Never install or download Electron.** Use `ELECTRON_SKIP_BINARY_DOWNLOAD=1`. Native Node
   addons are built for plain Node, not the Electron ABI.
7. **Branding is Tenacity OSS / Continuum** everywhere user-visible. Keep Microsoft's MIT notice
   in `LICENSE.txt` and `ThirdPartyNotices.txt` (the license requires it).
8. **Commits:** small, imperative and scoped (`strip: remove chat contrib`,
   `main: port storage channel`, `python: add ty language server`). Each commit leaves the
   tree green for the checks below.

## Repository layout

```
src/                 Workbench + shared TypeScript (from Code-OSS). Layers: common, browser, node,
                     electron-browser (renderer side, talks only via window.vscode),
                     electron-main (being replaced by src-tauri; delete as you port).
src-tauri/           Rust main process (Tauri 2 app, crate `tenacity`)
  src/lib.rs         app setup: window creation, protocol + IPC registration
  src/ipc.rs         renderer IPC: vscode:hello / vscode:message / named vscode:* channels
  src/protocol.rs    vscode-file:// (serves app files, allowed-roots check)
  tauri.conf.json    product name, bundle id, bundle settings
  capabilities/      Tauri permissions (vscode-file:// origin must be allowed explicitly)
crates/vscode-ipc/   VS Code's binary RPC protocol in Rust (value codec, framing, ChannelServer)
preload/preload.js   window.vscode for Tauri (replaces Electron's preload.ts)
extensions/          built-in extensions (being stripped; Python support will live here)
build/               Code-OSS gulp/TS build (Electron packaging parts are to be removed)
scripts/             helper scripts (see docs/WORKAROUNDS.md)
docs/                plan, architecture, audit, strip list, workarounds, decisions
```

## Architecture in one screen

```
Tauri app (Rust, src-tauri) = the main process
 ├─ window(s): WKWebView loading vscode-file://vscode-app/<root>/out/vs/code/electron-browser/workbench/workbench.html
 │    └─ preload/preload.js provides window.vscode (ipcRenderer, process, context, webFrame, …)
 ├─ vscode-file:// protocol (src-tauri/src/protocol.rs)
 ├─ IPC: one vscode_ipc::ChannelServer per window; services registered as Rust ServerChannels
 └─ spawns Node only for: extension host · shared process (extension mgmt / Open VSX) · pty host
```
The details, and the mapping from each upstream `electron-main` service to its Rust module, are in
`docs/ARCHITECTURE.md`.

## Commands

```bash
# Rust: test everything (IPC codec/server, protocol)
cargo test --workspace

# Run the app (needs the workbench compiled into out/, see PLAN step 2)
cargo run -p tenacity                 # TENACITY_APP_ROOT=<dir> overrides where out/ is read from

# Compile the TypeScript workbench (after `pnpm install`, see PLAN step 2)
ELECTRON_SKIP_BINARY_DOWNLOAD=1 pnpm install
pnpm run compile

# Upstream checks to keep green while stripping
pnpm run valid-layers-check
pnpm run typecheck-client

# What still depends on Electron (must shrink to zero)
node scripts/audit-electron-usage.mjs > docs/electron-api-inventory.md
```

## Toolchain

- Node **24.22.3** (`.nvmrc`; any 24.x at or above it works, e.g. `brew install node@24`, keg-only), pnpm via corepack (`corepack enable`), Rust stable (≥ 1.85, edition 2024).
- macOS: Xcode command-line tools. Nothing else is needed for Tauri.
- CI: `.github/workflows/macos.yml` (cargo test + build on macos-latest). The repo is private,
  so macOS minutes bill at 10×. Keep the workflow lean and path-filtered.

## Where to start (next session)

`docs/PLAN.md` → the first unchecked step. Steps 1, 2 and part of 5 (IPC codec, protocol, preload) are
done. **Step 3 (strip) is next.**

## Gotchas already found

- Tauri treats `vscode-file://` as a *remote* origin: IPC from it only works because
  `capabilities/workbench.json` lists it under `remote.urls`. Verify this on macOS first.
- Tauri invokes can complete out of order, so the preload sends RPC frames one at a time
  (queue). Batch them if profiling shows a problem.
- `platform.ts` decides "native vs web" from `window.vscode.process`, and "Electron" from
  `process.versions.electron`. The preload leaves `electron` out on purpose.
- `vscode-ipc` ints are 32-bit and VQL-encoded with `>>>` semantics (negative = 5 bytes). Tests
  pin the exact bytes.
