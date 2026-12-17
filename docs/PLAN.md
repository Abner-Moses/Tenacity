# Plan

Tenacity OSS: the VS Code workbench, stripped to the essentials, on Tauri with a Rust main
process. macOS first. Work in **tracer bullets**: get one thin path working end to end, then widen
it. Every step ends green (its gate passes) and is committed.

Status key: ✅ done · ◐ partly done · ☐ not started

---

## ✅ Step 1: Repo and foundations
- One clean initial commit, laid out as our own project. Microsoft's repo tooling is removed.
- `product.json` rebranded (Tenacity OSS / Continuum / `tenacity://` / Open VSX).
- Rust workspace: `crates/vscode-ipc` (protocol, tested) and `src-tauri` (window, `vscode-file://`,
  IPC bridge).
- `preload/preload.js`: `window.vscode` on Tauri.
- CI: `.github/workflows/macos.yml`.
- Docs: this folder + `CLAUDE.md`.

**Gate (passed on Linux, needs a first macOS run):** `cargo test --workspace` green; the app
starts and serves `vscode-file://`.

## ✅ Step 2: Toolchain and baseline compile
1. Install Node 24.22.3 (`.nvmrc`) and `corepack enable` (pnpm comes from `package.json#packageManager`).
2. `ELECTRON_SKIP_BINARY_DOWNLOAD=1 pnpm install`. Native addons must build for **Node**, not
   Electron 43. Set `npm_config_runtime=node` and `npm_config_target=24.22.3`, or remove the
   `nativeBuild` block in `package.json`. If it's more than two env vars, write
   `scripts/install.mjs` and log it in WORKAROUNDS.md.
3. `pnpm run compile` → `out/` exists. Record how long it takes and any failures in AUDIT.md.
4. `cargo run -p tenacity`. The window loads `workbench.html` and fails at
   `vscode:windowConfig` (expected until step 5). Check the WKWebView console (Safari →
   Develop menu): **ES modules load over `vscode-file://`**. This is the first macOS risk to
   retire. If WKWebView refuses module scripts from a custom scheme, switch to a loopback HTTP
   origin served by Rust before going further.

**Gate:** `out/` builds; the workbench HTML and JS load in the Tauri window on macOS.
*Passed 2026-12-01 on macOS (details in AUDIT.md findings).*

## ✅ Step 3: Strip
**Done (2026-12-05).** All of ROADMAP Level 1 is deleted and committed one item per commit (telemetry, accounts,
policy, 1DS deps, update UI reduced, remote UI). Gates green. How it was done: CLAUDE.md → "Finishing the strip".

Follow `STRIPPED.md` group by group (AI → Microsoft cloud → other removals). Don't port
anything you're about to delete.

**Gate per group:** `pnpm run compile`, `pnpm run valid-layers-check`, the touched unit tests.

## ✅ Step 4: Branding
Done: `product.json`, `tauri.conf.json` (name, bundle id, copyright), **app icon** (2026-12-01: the project's
pixel-art lighthouse, cleaned up: smooth rounded corners, Apple's 824/1024 icon grid, C2PA metadata removed;
sources `resources/tenacity/logo-{day,night}.svg`; 2026-12-02: both logos cleaned up (tower kept as drawn, banded sky, rounded day clouds, re-shaded day rock, straight night beam behind the tower, stars, a hidden `>_` prompt in the lantern glass); the day logo has no beam and an unlit lamp; app icon = day version in `src-tauri/icons/icon.{png,icns}`).
2026-12-05: user-visible `localize()` strings, the editor playground and the trusted-domains file now say "Tenacity OSS" instead of "VS Code" / "Visual Studio Code" (the About dialog already shows `nameLong`; it has no copyright line). Left on purpose: extension-author schema descriptions (`extensionsRegistry.ts`), theme IDs, telemetry/debug/test strings, `Code - OSS Dev` dev-product fallback.
Dev user-data folder renamed to `tenacity-oss-dev` (TS + Rust, 2026-12-05); the dev extensions control file `.vscode-oss-dev` is now `.tenacity-oss-dev`. Copilot versions and product fields removed. Step 4 is done; `scripts/code-oss-launcher` still mentions code-oss-dev.

## ✅ Step 5: Rust main, tracer bullet (one window you can edit files in)
Done: IPC protocol (`crates/vscode-ipc`), `vscode_hello`/`vscode_message` bridge, `vscode-file://`, preload,
**5.1** (`window_config.rs`, `shell_env.rs`), **5.2** (`services/{logger,storage,files}.rs`) and, on
2026-12-05 (ROADMAP 2.1-2.7), `nativeHost` (the methods startup calls, and the dialogs: ROADMAP 3.1),
`userDataProfiles` (default profile only), `workspaces` (recently opened), `keyboardLayout` (macOS TIS)
and `menubar` (native macOS menu). Verified on the stripped workbench: the window opens a folder, restores
the editor, shows the native menu bar, and the tracer log has 0 `NotImplemented` lines.
**Gate passed 2026-12-05 (ROADMAP 2.9, by hand):** edited `/tmp/t/a.py`, saved (the line is on disk),
quit with Cmd+Q, relaunched: `/tmp/t` reopened with `a.py`. **Next: the ROADMAP 4.6 hand checks (Level 4 code incl. 4.7 done 2026-12-16), then 5.1; Level 3 manual checks pending.** 2026-12-15: the 2026-12-06 review fixes and all known errors are fixed and merged into `claude/3.10-windows` (test-node 0 failing); details in `docs/HANDOFF.md` "Now".
The original plan, in order. After each one, reload the window and see how far the workbench gets.
1. `vscode:windowConfig`: build `INativeWindowConfiguration` in Rust (see the upstream
   construction in `platform/windows/electron-main/windowImpl.ts` and `windowsMainService.ts`).
   Minimum: `windowId`, `mainPid`, `appRoot`, `execPath`, `userEnv`, `nls`, `product`, `homeDir`,
   `tmpDir`, `userDataDir`, `profiles` (default only), `workspace` (from argv), `colorScheme`,
   `logLevel`, `logsPath`, `machineId`, `os`, `zoomLevel`. Plus `vscode:fetchShellEnv` (macOS
   GUI apps don't inherit the login shell's env, so run `$SHELL -ilc env` like
   `platform/shell/node/shellEnv.ts`).
2. Channels `logger`, `storage` (rusqlite, same `state.vscdb` schema), `localFilesystem`
   (`std::fs` + `notify` watcher; error **names** must match `FileSystemProviderErrorCode`).
3. The workbench now asks for `nativeHost` methods. Implement them as they're hit; for anything a
   stripped feature used, delete the caller instead of implementing it.

**Gate:** open a folder, edit a file, save, reload: the window restores the same state.

## ☐ Step 6: Rust main, the rest of the native surface
`nativeHost` (rest), dialogs (`rfd` or `tauri-plugin-dialog`), native macOS menu (`menubar`),
`workspaces` + recents, hot exit/backups, lifecycle (quit veto, close veto), Keychain
(`encryption`), `keyboardLayout`, `tenacity` shell command (`launch`), `tenacity://` (`url`),
Finder open-file events, multiple windows, auxiliary (floating) editor windows.

**Gate:** a manual checklist on macOS (`docs/HAND-CHECKS.md` A1, A2): menus, dialogs, recent folders, quit with
unsaved changes, reopen restores the session, `tenacity .` from a terminal.

**Status 2026-12-17:** code done and reviewed (3.1-3.10, 3.12; 3.6 Keychain on `claude/3.6-keychain`); waits for the owner's hand checks.

## ☐ Step 7: Node processes
- **Pipe broker:** a DOM `MessageChannel` in the preload, pumped over a Tauri binary `Channel` to
  Rust, which bridges it to the Node process over a Unix socket. This implements
  `ipcMessagePort.acquire` (upstream: `base/parts/ipc/electron-browser/ipc.mp.ts`).
- **Extension host:** spawn bundled Node with `out/bootstrap-fork.js --type=extensionHost`, using the
  named-pipe connection mode already in `workbench/api/node/extensionHostProcess.ts`
  (`ExtHostConnectionType.Socket`/IPC). Upstream framing: `base/parts/ipc/common/ipc.net.ts`.
- **Shared process:** run `code/electron-utility/sharedProcess/sharedProcessMain.ts` under Node
  with a small `process.parentPort` polyfill (the only Electron-specific part). Extension
  install, update and scan against Open VSX.
- **Pty host:** `platform/terminal/node/ptyHostMain.ts` under Node with the same polyfill.

**Gate:** built-in git, TypeScript and JSON extensions activate; the terminal runs a shell; an
extension installs from Open VSX (`docs/HAND-CHECKS.md` A3).

**Status 2026-12-17:** code done and reviewed (ROADMAP 4.1-4.5, 4.7); waits for the owner's hand checks.

## ☐ Step 8: Webviews
Serve `vscode-webview` content from a token-protected loopback origin
(`http://127.0.0.1:<port>`), because WebKit won't run service workers on custom schemes.
Upstream's web build does the same (`webviewExternalEndpoint`).

**Gate:** markdown preview, an extension's details page, release notes (`docs/HAND-CHECKS.md` A4).

**Status 2026-12-17:** code done and reviewed (`claude/5.1-webviews`, W14, W67); waits for the owner's hand checks.

## ☐ Step 9: Python (see PYTHON.md)
**Gate:** in a uv project, diagnostics come from Ruff and ty, format-on-save works, go-to-definition
works, a breakpoint hits under debugpy, and pytest tests show in the Testing view (`docs/HAND-CHECKS.md` B1).

**Status 2026-12-17:** code done and reviewed (Ruff, ty, interpreter picker, run file, debugpy, pytest); waits for the owner's hand checks.

## ✅ Step 10: Updater foundation
`tauri-plugin-updater` with signature verification, a "Check for Updates…" command, and
product.json `updateUrl` + `updatePublicKey` (empty = disabled; Rust can't read user settings, W68). No release server yet.

**Status 2026-12-17:** done (ROADMAP 7.1, 7.2).

**Gate:** a test against a local manifest with a signed dummy build.

## ☐ Step 11: Packaging
`cargo tauri build` → `Tenacity OSS.app` + `.dmg`. Stage `out/`, built-in extensions, production
`node_modules`, a Node 24 binary and the Ruff/ty binaries as Tauri `resources`
(write `scripts/stage-resources.mjs` at this point, not before). Code signing and notarization
come when an Apple Developer ID is available.

**Gate:** CI produces a `.dmg` that launches on a clean Mac and passes the step 6 checklist (`docs/HAND-CHECKS.md` C).

**Status 2026-12-17:** 8.1 staging written and reviewed; review fixes and `cargo tauri build` in progress on `claude/8.2-bundle` (see HANDOFF).

---

## Later (not scheduled)
- Windows support (WebView2 is Chromium, so fewer workarounds than macOS).
- Pty host in Rust (`portable-pty`) if it simplifies packaging.
- Replace the remaining native Node addons with Rust where it removes a toolchain.
- A self-test mode (`--self-test`) for CI that drives the app and saves screenshots.
