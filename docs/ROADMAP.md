# Roadmap (prioritized)

How to use this file: find the lowest level with an unchecked task and start there. Do the tasks
in order. Never start a level before the level above it passes its gate. Do one commit per task.
In that same commit, tick the checkbox here and update `docs/PLAN.md`. Run each verify command
and read its output before you tick a box.

**How the work is staffed:** see CLAUDE.md "Team model": the lead splits the work into small tasks
(developers, juniors, writers, testers, senior reviewers on Opus 5.6), each run in its own git
worktree, and merges each branch after a senior review.

**Each item is a brief.** An agent reads only its item text and the files the item names. When you
finish an item, rewrite the next one so it holds: goal, files to read (with line ranges), files to edit,
commands, "done when", gotchas, what to report (CLAUDE.md "Self-contained task briefs").

## Level 0: Setup (once per machine)

Follow "Set up a Mac" in [`DEVELOPING.md`](DEVELOPING.md#set-up-a-mac-once).

## Level 1: Finish the strip (PLAN step 3)

Current state (2026-12-05): **Level 1 is done.** The strip is merged into `claude/great-johnson-yfcc6q` (from
`claude/L1-strip-finish`) and all four gates pass (`wip/strip` is obsolete). Next: Level 2, item 2.1.

**Warning: do not run `pnpm run compile` until typecheck shows 0 errors.** A compile of half-deleted
sources leaves `out/` with broken imports. The app then shows an empty window.

- [x] 1.1 Check out the branch. Run `git fetch && git checkout wip/strip`. Read the progress log at the
  end of `docs/STRIPPED.md`. Done when: `git branch --show-current` prints `wip/strip`.
- [x] 1.2 Fix the typecheck errors by DELETING code. Run `pnpm run typecheck-client 2>&1 | grep -c "error TS"`.
  Work on one file at a time. Rules:
  - Delete the code that uses a removed feature.
  - Do not re-create a removed type, constant or service to make an error go away.
  - If the error is in a feature listed in `docs/STRIPPED.md` group 2 or 3, delete that feature.
  - Do not add stubs that fake success. The only exception is the inert `vscode.chat` / `vscode.lm`
    namespaces (see 1.3).
  Done when: the grep count is `0`.
- [x] 1.3 Keep the extension API namespaces inert. In `src/vs/workbench/api/common/extHost.api.impl.ts`,
  `chat`, `lm`, `ai`, `speech` and `interactive` stay as objects. Models, participants and registrations
  return no-op disposables. Done when: the file has no imports of deleted files, and 1.2 still passes.
- [x] 1.4 (done 2026-12-05, by Claude: 9b1cab4b, 0c55ab98, fce79080, 90254167, c8ee972c) Finish STRIPPED.md group 2. Do these sub-items **in this order, one commit each**
  (`strip: remove <sub-item>`), all four gates green before each commit.
  Already done: Settings Sync, Cloud Changes, dataChannel/share/meteredConnection/emergencyAlert.
  - [x] 1.4a (→ Codex C1) **Telemetry and experiments.** Half-done on branch `wip/telemetry-strip`:
    `git fetch origin wip/telemetry-strip && git stash apply FETCH_HEAD`, then `pnpm run typecheck-client`.
    ~10 errors remain; fix each one like this:
    - `cliProcessMain.ts`, `sharedProcessMain.ts`, `code/electron-main/app.ts`: delete the telemetry
      appender/service construction; register `NullTelemetryService` from
      `platform/telemetry/common/telemetryUtils.ts` where an `ITelemetryService` is required.
    - `mainThreadTelemetry.ts` / `extHostTelemetry.test.ts`: keep the ext-host `vscode.env.telemetry*`
      API shape (extensions call it) but always report telemetry as disabled (`isTelemetryEnabled: false`);
      delete tests that assert events are sent.
    - `update/browser/updateExperiments.ts` and `terminalContrib/typeAhead` experiment code: delete the
      experiment branch, keep the default behaviour.
    - `workbench.desktop.main.ts` import of `customEndpointTelemetryService`: delete the import line
      (the service file is gone).
    - Keep `ITelemetryService` (interface) and the null implementation: hundreds of files inject it.
      Do NOT strip every `telemetryService.publicLog2(...)` call; they are no-ops on the null service.
  - [x] 1.4b (→ Codex C2) **Accounts.** `platform/defaultAccount` + `workbench/services/accounts` (the Copilot/GitHub
    "default account"; ~30 files use `IDefaultAccountService`). Delete both folders. In each caller,
    delete the code path that reads the default account (it only served Copilot, entitlements and
    sync). Keep `workbench/services/authentication` (extensions use `vscode.authentication`).
    Find callers: `grep -rl "IDefaultAccountService\|platform/defaultAccount/" src/vs`.
  - [x] 1.4c (→ Codex C3) **Policy.** Keep `platform/policy/common/policy.ts` (`IPolicyService`, `NullPolicyService`):
    the configuration service needs the interface. Delete the implementations:
    `platform/policy/node/*`, `platform/policy/common/{filePolicyService,fileManagedSettings*,nativeManagedSettingsIpc,managedSettingsFreshness,copilotManagedSettings,multiplexPolicyService,policyIpc}.ts`,
    `workbench/services/policies/*` (account policy gate, managed settings UI). Register
    `NullPolicyService` wherever `code/electron-main` or the workbench main files created a real one.
    Then remove `@vscode/policy-watcher` from `package.json` and run `pnpm install`.
  - [x] 1.4d (→ Codex C4) **1DS deps.** `grep -rn "@microsoft/1ds" src build package.json`; when only `build/` hits
    are left (Azure/Electron packaging, group 4), remove the entries from `package.json`, `pnpm install`.
- [x] 1.5 (done 2026-12-05, by Claude: 0f69af51, e906c0f2, 3e63c6aa) Finish STRIPPED.md group 3. Already done: process explorer, Electron update implementations.
  - [x] 1.5a (→ Codex C5) **Update UI.** In `workbench/contrib/update/browser/` keep `update.contribution.ts` and
    `update.ts` reduced to the "Check for Updates…" command and the "restart to update" notification.
    Delete `postUpdateWidget.ts`, `outdatedBuildReminder.ts`, `updateTitleBarEntry.ts`,
    `updateTooltip.ts`, `updateExperiments.ts`, `unattendedRestartParticipants.ts` and their registrations.
    `IUpdateService` has no main-process implementation until the Rust updater (step 10), but
    `workbench.desktop.main.ts:41` still imports `services/update/electron-browser/updateService.js`,
    which calls the unported `update` channel. Replace that import with
    `./services/update/browser/updateService.js` (`BrowserUpdateService`, idle without an update URL)
    and delete `services/update/electron-browser/`. Add a W-row in
    `docs/WORKAROUNDS.md` for this shortcut.
  - [x] 1.5b (→ Codex C6) **Remote UI.** `workbench/contrib/remote`: delete what typecheck allows; keep
    `IRemoteAgentService` returning "no remote" (core code asks it).
- [x] 1.6 Remove leftover AI devDependencies from `package.json` (repo root):
  `@anthropic-ai/claude-agent-sdk`, `@openai/codex`, `@modelcontextprotocol/sdk`.
  First run `grep -rn "@anthropic-ai/claude-agent-sdk\|@openai/codex\|@modelcontextprotocol/sdk" src build`.
  If a hit is in code you are deleting, delete it first. Then remove the entries from `package.json`.
  Done when: the grep prints no hits and `pnpm install` exits 0.
- [x] 1.7 Gate A, typecheck: `pnpm run typecheck-client 2>&1 | grep -c "error TS"` prints `0`.
- [x] 1.8 Gate B, layers: `pnpm run valid-layers-check` exits 0.
- [x] 1.9 Gate C, compile: `pnpm run compile` exits 0. Only run it now, after 1.7 passes.
- [x] 1.10 Gate D, tests: `pnpm run test-node` (about 3 min). Every failure listed must be under the
  title "Extension Gallery Service" (there were 14 before the strip; there may be fewer now). Any
  failure under any other title fails the gate: fix it by deleting the test only if it tests a
  removed feature, otherwise fix the code.
- [x] 1.11 (superseded: the strip was committed one item per commit, not in three pieces) Commit in three pieces. Use these messages:
  - `strip: remove AI` (group 1 and the AI devDependencies)
  - `strip: remove Microsoft cloud services` (group 2)
  - `strip: remove extras` (group 3 and the other removals)
  Each commit must still follow the rules in CLAUDE.md.
- [x] 1.12 (done 2026-12-05) Tick every finished item in `docs/STRIPPED.md` and add the final log line. Update
  `docs/PLAN.md` step 3 to done, and the "Finishing the strip" section of `CLAUDE.md`.
  Commit with `strip: tick checklist`.
- [x] 1.13 Merge `wip/strip` into `claude/great-johnson-yfcc6q`. Run `git checkout claude/great-johnson-yfcc6q`,
  then `git merge wip/strip`. Run the gates 1.7 to 1.10 again on the merged tree. Then `git push`.
  Done when: all four gates pass on `claude/great-johnson-yfcc6q` and the push succeeds.

## Level 2: Make the workbench appear (PLAN step 5, tracer bullet)

Gate for step 5, after the strip: open a folder, edit a file, save, reload. The window restores the same state.

**The loop.** Use the commands in CLAUDE.md "Continuing step 5". Run the app, read the log, port exactly
what the log names, repeat. Read the first `[renderer] ...` line first.

- [x] 2.1 (done 2026-12-05, `acaaaac0`: first errors were the IPC hello/Initialize frames and a missing product field) Run the tracer once with a folder argument. Run `pnpm run compile`, then `cargo build -p tenacity`,
  then `./target/debug/tenacity /path/to/some/folder 2> /tmp/tenacity.log &`, `sleep 15`,
  `pkill -f target/debug/tenacity`, then `grep -v "^vscode-file" /tmp/tenacity.log | head -40`.
  Done when: the log has no `[renderer]` lines, or you have written down the first one.
- [x] 2.2 (done 2026-12-05, `0249f095`) Port what the log names, one channel or method at a time. Use the "How a Rust channel is added"
  section of CLAUDE.md. Add the module under `src-tauri/src/services/`, register it in
  `src-tauri/src/ipc.rs` (`vscode_hello`), and run `cargo test --workspace` (exit 0).
  Done when: the log no longer shows `NotImplemented` for that name.
- [x] 2.3 (done 2026-12-05, `ac7ccee2`, `717c6617`) Port `userDataProfiles`. Upstream: `src/vs/platform/userDataProfile/electron-main`. Rust target:
  `src-tauri/src/services/profiles.rs`. Events, plus create and remove. Default profile only.
  Done when: the tracer log has no `userDataProfiles` entries and `cargo test --workspace` exits 0.
- [x] 2.4 (done 2026-12-05, `c339559e`) Port `workspaces`. Upstream: `src/vs/platform/workspaces/electron-main`. Rust target:
  `src-tauri/src/services/workspaces.rs`. Methods: `getRecentlyOpened`, `addRecentlyOpened`,
  `removeRecentlyOpened`, `clearRecentlyOpened`. Store recents in the storage channel, as upstream
  `workspacesHistoryMainService.ts` does. Add a unit test for the recents list (add, dedupe, limit).
  Done when: `cargo test --workspace` exits 0 and the tracer log has no `workspaces` entries.
- [x] 2.5 (done 2026-12-05, `fac9b6c1`) Port `keyboardLayout`. Upstream: `src/vs/platform/keyboardLayout/electron-main`. Rust target:
  `src-tauri/src/services/keyboard_layout.rs`. Method: `getKeyboardLayoutData`. Use macOS TIS.
  Done when: the tracer log has no `keyboardLayout` entries.
- [x] 2.6 (done 2026-12-05, `8319d09c`, `d7428ad4`; the menu shows, clicks untested by hand) Port `menubar`. Upstream: `src/vs/platform/menubar/electron-main/menubar.ts`. Rust target:
  `src-tauri/src/services/menubar.rs`. Method: `updateMenubar`, which builds a Tauri native menu.
  Done when: the app shows a native macOS menu bar, and the tracer log has no `menubar` entries.
- [x] 2.7 (not needed 2026-12-05: the tracer never calls `url`; `tenacity://` URLs are 3.8) Port `url`. Upstream: `src/vs/platform/url/electron-main`. Rust target: `src-tauri/src/services/url.rs`.
  Done when: the tracer log has no `url` entries.
- [x] 2.8 (done as 4.2) Port `extensionHostStarter` (this is PLAN step 7 work, so only start it after Level 4 is planned).
  Upstream: `src/vs/platform/extensions/electron-main/extensionHostStarter.ts`. Rust target:
  `src-tauri/src/services/ext_host.rs`. Done when: the extension host starts (see Level 4).
- [x] 2.9 Gate for Level 2 (passed 2026-12-05, by hand: save on disk, reopen restores `a.py`) (manual: needs a person, or Accessibility permission for the terminal so
  `osascript` may send keystrokes; without it osascript fails with error 1002).
  Goal: prove the window keeps its state across a restart.
  Commands: `pnpm run compile` (only if `src/` changed), `cargo build -p tenacity`,
  `mkdir -p /tmp/t && echo 'print("hi")' > /tmp/t/a.py`, `./target/debug/tenacity /tmp/t 2> /tmp/tenacity.log &`.
  Steps: open `a.py`, type a line, Cmd+S, Cmd+Q; run the same command again.
  Done when: `cat /tmp/t/a.py` shows the new line, the app reopens `/tmp/t` with `a.py` in the editor, and
  `grep -c NotImplemented /tmp/tenacity.log` prints `0` (it did on 2026-12-05, before the edit test).
  Gotchas: Cmd+Q must quit (no close veto is ported yet, 3.5). The remaining `Unknown channel` lines
  (`localPty`, `extensionHostStarter`, `utilityProcessWorker`, `externalTerminal`,
  `extensionhostdebugservice`, shared-process MessagePorts) are Level 4 work, not 2.9 failures. The
  `[unhandled rejection] @...async.js` lines are cancelled extension searches (W28 forwards them).
  Report: pass/fail per check; record it in `docs/PLAN.md` step 5 and tick this box.

## Level 3: Native macOS surface (PLAN step 6)

Gate: a manual checklist on macOS. **It doesn't exist yet: first add a section "Step 6 checklist" to
`docs/AUDIT.md`** with one line per item: menus work, open/save dialogs work, File > Open Recent lists
folders, quitting with unsaved changes asks first, reopening restores the session, `tenacity .` from a
terminal opens the folder. Tick each line there when it passes.

- [x] 3.1 (done 2026-12-05, W38) Finish `nativeHost` dialogs: `showMessageBox`, `showOpenDialog`, `showSaveDialog`, `pick*AndOpen`.
  Use `tauri-plugin-dialog` (decision 2026-12-05; it uses `rfd` underneath).
  Done when: opening a file from the File menu shows a native dialog and returns a path.
- [x] 3.2 (code done 2026-12-05, W39; hand check passed 2026-12-26) Native menu. Done when: each menu entry from the workbench appears, and one shortcut runs its command.
- [x] 3.3 (code done 2026-12-05, W41; hand check passed 2026-12-26) Recent folders. Done when: a folder opened once appears under File > Open Recent after restart.
- [x] 3.4 (code done 2026-12-05, W40; hand check passed 2026-12-26) Hot exit and backups (upstream `backupMainService.ts`). Done when: an unsaved edit survives a quit and restart.
- [x] 3.5 (code done 2026-12-05, W42; hand check passed 2026-12-26) Quit and close veto (upstream `lifecycleMainService.ts`). Done when: quitting with unsaved changes asks first.
- [x] 3.6 (done 2026-12-17 by Claude, W69; real Keychain: HAND-CHECKS B2) (→ Codex C8) Keychain: `encryption` channel with the `keyring` crate (`src-tauri/src/services/encryption.rs`).
  Done when: a stored secret reads back after restart.
- [x] 3.7 (code done 2026-12-06, W43, W44; checked in the built app 2026-12-26, except the install command itself) `tenacity` shell command (`launch` channel). Done when: `tenacity .` in a terminal opens this folder
  in the running app.
- [x] 3.8 (code done 2026-12-06, W46, W47; test after Level 8) `tenacity://` URLs (`url` channel). Done when: `open "tenacity://..."` in a terminal reaches the app. Test by hand after Level 8 packaging (decision 2026-12-05).
- [x] 3.9 (code done 2026-12-06, W45; test after Level 8) Finder open-file events. Done when: a file dropped on the app icon opens in the app. Test by hand after Level 8 packaging (decision 2026-12-05).
- [x] 3.10 Multiple windows. Remove the "window id 1" shortcut (W24 in `docs/WORKAROUNDS.md`) and update the row. Done 2026-12-06 (code, reviewed); manual checks are in docs/HANDOFF.md.
  Done when: File > New Window opens a second window, and each window has its own folder.
- [ ] 3.11 (only Escape in a save prompt is left, HAND-CHECKS A1.4) Gate: run the "Step 6 checklist" in `docs/AUDIT.md`. All items pass. Steps: `docs/HAND-CHECKS.md` A1.
- [x] 3.12 Broadcast onDidChangeStorage to the other windows (W52). Done 2026-12-15 (`claude/fix-storage`); manual check: two windows, change a setting-backed storage value in one (e.g. toggle the sidebar or open a view), the other sees it without reload.

## Level 4: Node processes (PLAN step 7)

- [x] 4.1 (code done) MessagePort broker. A DOM `MessageChannel` in `preload/preload.js`, pumped over a Tauri binary
  `Channel` to Rust, bridged to Node over a Unix socket (W12). Done when: `ipcMessagePort.acquire` returns a port.
  Progress 2026-12-06: Rust broker (message_port.rs) and Node shim (ipc.tenacityPort.ts, 4.3) done and tested; not wired to a process yet. Framing decision: one 4-byte length-prefixed codec on every port.
- [x] 4.2 (code done, hand check in 4.6) Extension host. Spawn bundled Node with `out/bootstrap-fork.js --type=extensionHost`, using
  named-pipe mode in `src/vs/workbench/api/node/extensionHostProcess.ts`. Framing: `src/vs/base/parts/ipc/common/ipc.net.ts`.
  Progress 2026-12-16: 4.2a and 4.2b done and reviewed (channel registered; the host claims its renderer port from `Ports` by nonce, W63). Hand check in 4.6.
- [x] 4.3 (code done, hand check in 4.6) Shared process. Run `src/vs/code/electron-utility/sharedProcess/sharedProcessMain.ts` under Node with
  a small `process.parentPort` polyfill (W13). Done when: an extension installs from Open VSX.
  Progress 2026-12-16: done in code and reviewed (shared_process.rs, W64: one process per app, ready timeout, restart on demand, capped). Hand check in 4.6.
- [x] 4.4 (code done, hand check in 4.6) Pty host. Run `src/vs/platform/terminal/node/ptyHostMain.ts` under Node with the same polyfill.
  Progress 2026-12-06: done in code (child-process path, localPty bridge, restart, profiles); manual check: a terminal runs a shell.
- [x] 4.5 File watcher. Route the universal watcher to `src-tauri/src/services/files.rs` (`notify`), see W26. Done 2026-12-06.
- [x] 4.6 (passed 2026-12-26) Gate: built-in git, TypeScript and JSON extensions activate; the terminal runs a shell; an extension Steps: `docs/HAND-CHECKS.md` A3.
  installs from Open VSX.
  Progress 2026-12-16: checked through the app's logs: git, TypeScript (TS server starts), JSON activate in a trusted folder; CLI files open; Open VSX gallery reachable. The hand checks passed on 2026-12-26.
- [x] 4.7 (done 2026-12-16, senior-reviewed: Python = Ruff + ty clients and interpreter picker; Rust = rust-analyzer; C/C++ = clangd; servers run only in trusted workspaces, highlighting everywhere; vscode-languageclient 12) New built-in language extensions (decision 2026-12-05): Python (Ruff + ty, `docs/PYTHON.md`), Rust
  (rust-analyzer), C/C++ (clangd), more as requested. Start only after 4.6 passes (they run in the
  extension host). Confirm the list and order with the project lead first; write one brief per language.

## Level 5: Webviews (PLAN step 8)

- [x] 5.1 (code done, hand check in 5.2) Serve `vscode-webview` content from a token-protected loopback origin `http://127.0.0.1:<port>` (W14).
  Progress 2026-12-17: code done and senior-reviewed on `claude/5.1-webviews` (webview_server.rs: 127.0.0.1, per-run token, Host check `<52 chars [0-9a-v]>.localhost:<port>`, 3-file allow-list; nav guard uses the same Host rule; CSP frame-src `http://*.localhost:*`; no-op `webview` channel, W67). Left: the 5.2 hand check (markdown preview renders).
- [x] 5.2 (passed 2026-12-26; release notes: the command doesn't exist) Gate: markdown preview, an extension's details page, and release notes all render. Steps: `docs/HAND-CHECKS.md` A4.

## Level 6: Python (PLAN step 9, see `docs/PYTHON.md`)

- [x] 6.1 (done 2026-12-16 with 4.7: ruff 0.17.7, ty 1.4.0, sha256-checked) Write `scripts/fetch-python-tools.mjs` and `scripts/python-tools.json` (pinned versions). Log it in `docs/WORKAROUNDS.md` S4.
- [x] 6.2 (code done, hand check in 6.3) Extend `extensions/python` (interpreter picker, run file, debugpy, pytest). Do not create a second extension.
  Progress 2026-12-17: code done and reviewed (run file, debugpy, pytest); hand check: HAND-CHECKS B1.
- [x] 6.3 (passed 2026-12-26) Gate: the six acceptance checks in `docs/PYTHON.md` pass on a fresh `uv init` project. Steps: `docs/HAND-CHECKS.md` B1.

## Level 7: Updater (PLAN step 10)

- [x] 7.1 (done 2026-12-17, W68) Add `tauri-plugin-updater` with signature checks. Add "Check for Updates…" and an `update.url` setting (empty = disabled).
  Note: product.json `updateUrl` + `updatePublicKey` replace the setting (Rust cannot read user settings).
- [x] 7.2 (done 2026-12-17: cargo tests serve a manifest from 127.0.0.1 with a key made at test time; tampered archive, wrong key and unsigned version are rejected) Gate: a test against a local manifest with a signed dummy build.

## Level 8: Packaging (PLAN step 11)

- [x] 8.1 (done 2026-12-26, senior-reviewed) Write `scripts/stage-resources.mjs` (S3 in `docs/WORKAROUNDS.md`). Stage `out/`, built-in extensions, production `node_modules`,
  Node 24 and the Ruff/ty binaries.
- [x] 8.2 (done 2026-12-26, senior-reviewed: `node scripts/bundle-macos.mjs`, W70-W72; .app 785 MB, dmg 369 MB, release app runs its bundled Node) Run `cargo tauri build`. Done when: `Tenacity.app` and a `.dmg` are produced.
  Then run the 3.8 and 3.9 manual checks on the built .app (`open "tenacity://..."`, drop a file on the Dock icon).
  The 3.8/3.9 checks are `docs/HAND-CHECKS.md` C.
- [ ] 8.3 Gate: CI produces a `.dmg` that launches on a clean Mac and passes the Level 3 checklist. Code signing Steps: `docs/HAND-CHECKS.md` C.
  and notarization wait for an Apple Developer ID.
  Progress 2026-12-26: CI `dmg` job written (`.github/workflows/macos.yml`, runs on workflow_dispatch and `v*` tags only); it passes. Left: a clean Mac (HAND-CHECKS C4) and signing.

## Level 9: Branding leftovers (PLAN step 4)

- [x] 9.1 (done 2026-12-05: About shows `nameLong`; no copyright line; Copilot fields removed, 53ea66cb) Update the About dialog text and copyright. Keep Microsoft's notice in `LICENSE.txt` and `ThirdPartyNotices.txt`.
- [x] 9.2 (done 2026-12-05, 6ec114d9) Update the welcome page wording.
- [x] 9.3 (done 2026-12-05, 6ec114d9) Find the remaining strings: `grep -rn "Code - OSS\|Visual Studio Code" src/vs --include=*.ts`.
  Change each user-visible one to Tenacity. Done when: the grep shows only code comments or license text.
- [x] 9.4 Rename the dev user-data folder `code-oss-dev` to a Tenacity name. Change BOTH
  `src/vs/platform/environment/node/userDataPath.ts` (line 48) and `src-tauri/src/window_config.rs` (line 117) in one commit.
  Done when: `grep -rn "code-oss-dev" src/vs/platform src-tauri/src` prints nothing.

## Level 10: Make it simpler (audit: `docs/simplify/README.md`)

Each item is a row of the audit's ranking; the finding it links to is the brief. One branch per item, all gates, then the
packaged app for anything marked medium risk.

- [x] 10.1 (done 2026-12-26) First round: files nothing loads, the Electron archive code, old packaging, Rust split by feature.
- [x] 10.2 (done 2026-12-26) Remove the usage reporting and experiment client from the built-in extensions (row 6, EXT-2).
- [x] 10.3 (done 2026-12-26) Reduce the diagnostics service to its one used method (row 9, PLAT-2).
- [x] 10.4 (done 2026-12-26) Remove the unused OAuth sign-in client (row 2, API-1).
- [x] 10.5 (done 2026-12-26) Delete Monaco as a product (row 8, EDIT-2 and BUILD-7).
- [x] 10.6 (done 2026-12-26) Delete the graphics-card renderer that needs a private package (row 10, EDIT-1). The other one (`on`) stays until the owner decides.
- [x] 10.7 (done 2026-12-26) Fix the small bugs under "Bugs found on the way" that are still open.
- [x] 10.9 (done 2026-12-27) Gate: the third round in `docs/HAND-CHECKS.md` on the built app, then merge `claude/10-integration` into the main line.
- [ ] 10.10 Bug: the language of an untitled file is never detected. `@vscode/vscode-languagedetection` 1.0.23 (used since the first
  commit) loads a second file, `dist/lib/979.js`, through Node's `require`, which a web worker doesn't have. The error only reaches the
  worker's console. Try 1.0.22 (two files fewer, so probably not split): change `package.json`, `pnpm install`, check that
  `dist/lib` has no numbered `.js` file, compile, stage, bundle, then type JavaScript into an untitled file: the status bar must
  change from Plain Text to JavaScript.
- [ ] 10.8 Waits for the owner: the command line program, the component explorer, the GitHub client, the `on` renderer (HANDOFF "Open questions").

## Rules that are never optional

- Strip means delete. Do not hide features behind flags. Do not leave stubs with fake logic.
- Keep the same IPC channel name, method names, argument shapes and error names as upstream.
- Never install or download Electron. Use `ELECTRON_SKIP_BINARY_DOWNLOAD=1`.
- Never commit a failing tree to `claude/great-johnson-yfcc6q`. Use a `wip/...` branch for unfinished work.
- Update the docs (`docs/PLAN.md`, `docs/WORKAROUNDS.md`, CLAUDE.md status) in the same commit as the change.
- Never edit `LICENSE.txt` or `ThirdPartyNotices.txt`.
- If `docs/DECISIONS.md` does not cover a choice, ask the project lead. Do not decide.
- macOS only for now. Do not write Windows or Linux code paths.

## When you are stuck

- Read the first `[renderer] ...` line in the tracer log. It is usually the real problem.
- Grep upstream for the channel or command name, for example `grep -rn "<name>" src/vs/platform`.
- Check `docs/WORKAROUNDS.md` and the "Gotchas already found" section of CLAUDE.md.
- Never paper over an error with a stub that fakes success. The only exception is the inert `vscode.chat` / `vscode.lm` namespaces.
- Ask the project lead when a choice is not in `docs/DECISIONS.md`.
