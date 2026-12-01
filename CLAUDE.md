# CLAUDE.md — Tenacity

Tenacity is a port of **Code - OSS (microsoft/vscode)** from Electron to **Tauri 2**, with a Node.js
sidecar for the parts of VS Code that must stay Node, and Rust replacing native addons and hot paths
over time. The goal is an editor that behaves the same as VS Code (same workbench, same extension
API, same settings and keybindings) without shipping Chromium.

> Upstream's own agent guide is in `AGENTS.md` and `.github/copilot-instructions.md`. Its coding
> conventions (tabs, `localize()`, DI services, layer rules) still apply to any edit under `src/`.

## Status

**Phase 0: audit and plan, waiting for owner approval.** Do not start porting work until the plan
in `tenacity/docs/PLAN.md` is approved. Approval and any changes the owner asks for are recorded
in `tenacity/docs/DECISIONS.md`.

## Repository layout

```
/                       Upstream code-oss snapshot (see tenacity/UPSTREAM). Treat it as vendored.
src/ extensions/ build/ …  Upstream. Change it only through the patch rules below.
tenacity/
  UPSTREAM              Upstream commit SHA this tree is based on.
  docs/
    AUDIT.md            Audit findings: where and how VS Code depends on Electron.
    PLAN.md             Porting plan (phases, architecture, risks).
    DECISIONS.md        Decisions the owner approved or changed (ADR-style log).
    WORKAROUNDS.md      Every logic workaround and extra script. KEEP THIS CURRENT.
    electron-api-inventory.md   Generated. Rebuild with the audit script after an upstream bump.
  scripts/              Tenacity-only tooling (audit, build, upstream sync).
  (planned) host/       Rust Tauri app (src-tauri equivalent): windows, menus, protocols, bridge.
  (planned) electron-shim/   Node package that implements the `electron` module on top of the host.
  (planned) preload/    Renderer-side `window.vscode` implementation over Tauri IPC.
  (planned) native/     Rust (napi-rs) replacements for VS Code's native Node addons.
  (planned) patches/    Registry of upstream source edits (one entry per touched upstream file).
```

## Core architecture (summary; details in PLAN.md)

- **Tauri host (Rust)** owns the OS side: windows and webviews, native menus, dialogs, clipboard,
  screen, custom protocols (`vscode-file`, `vscode-webview`, …), and secret storage.
- **Node main sidecar** runs upstream `out/main.js` (electron-main code) unchanged. Its
  `require('electron')` resolves to `tenacity/electron-shim`, which forwards calls to the host over a
  local socket ("host bridge").
- **Renderer** is the upstream sandboxed desktop workbench (`vs/code/electron-browser/workbench`),
  loaded in a Tauri webview. Upstream's preload is replaced by `tenacity/preload`, which gives
  the page the same `window.vscode` globals (`ipcRenderer`, `ipcMessagePort`, `webFrame`,
  `webUtils`, `process`, `context`).
- **Utility processes** (shared process, extension host, pty host, file watcher, agent host)
  are Node child processes; the shim emulates `utilityProcess` and `process.parentPort`.
- **MessagePorts** between renderer and utility processes are brokered by the host.

## Rules for working here

1. **Keep upstream edits small.** Prefer shims (electron-shim, preload, host) over editing `src/`.
   When an upstream edit is unavoidable:
   - keep it as small as possible and mark it with `// [tenacity]` comments,
   - add an entry to `tenacity/patches/README.md` (file, reason, how to drop it later),
   - log it in `tenacity/docs/WORKAROUNDS.md`.
2. **Log every workaround and helper script** in `tenacity/docs/WORKAROUNDS.md` as you add it.
   The owner asked for a complete list. This is a deliverable, not optional.
3. **Record findings as you go.** Facts you learn about upstream internals go in `AUDIT.md` (or a
   new doc under `tenacity/docs/`), not only in chat.
4. **Feature-detect, don't sniff.** The webview is WebKit on macOS/Linux and Chromium (WebView2) on
   Windows. Gate anything Chromium-only on capability checks.
5. **No Electron at runtime.** `electron` must never be downloaded or installed. Set
   `ELECTRON_SKIP_BINARY_DOWNLOAD=1` for installs.
6. **Native addons are built for Node, not Electron.** Upstream `package.json#nativeBuild` targets
   Electron 43. Our build overrides it to the bundled Node version.
7. Commit messages: imperative and scoped, e.g. `host: add vscode-file protocol`,
   `shim: emulate utilityProcess.fork`.

## Toolchain (verified in the cloud container)

- Upstream expects Node **24.22.3** (`.nvmrc`). The container has Node 22. Install 24 before you build.
- pnpm (upstream pins pnpm 12 via `packageManager`, and the container has 10.x, so use corepack).
- Rust 1.97 / cargo available.
- Tauri on Linux needs `libwebkit2gtk-4.1-dev libgtk-3-dev libsoup-3.0-dev librsvg2-dev`
  (available via apt, WebKitGTK 2.52). VS Code native modules need `libx11-dev libxkbfile-dev
  libsecret-1-dev libkrb5-dev`.
- `xvfb-run` exists for headless UI runs.

## Useful commands

```bash
# Regenerate the Electron inventory after touching upstream
node tenacity/scripts/audit-electron-usage.mjs . > tenacity/docs/electron-api-inventory.md
```
