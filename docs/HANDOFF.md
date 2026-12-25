# HANDOFF: where the last agent stopped

Every agent (Claude or Codex) reads this first and rewrites the "Now" section before it stops,
even mid-item. Keep it short and factual. Older entries move to "Log" (newest first, one paragraph
each). The plan itself lives in `docs/ROADMAP.md`; don't duplicate it here.

## Now

- Updated: 2026-12-26 by Claude (Opus 5.6 lead). Stopped mid-item at the owner's request.
- Where to work: the worktree `.claude/worktrees/final` (branch `claude/9-final`; it has a real `node_modules` and the last build in `target/release/bundle/macos/`). Push it with `git push origin claude/9-final:claude/6.2-python`. The main line `claude/great-johnson-yfcc6q` gets it only after the checks pass and the owner agrees.
- Active work: nobody. The next agent, Claude or Codex, claims the checks (CODEX-ROADMAP Part C). Codex: start from `docs/BRANCHES.md` "Current base", never on Claude's branch.
- Current item: the GUI checks in `docs/HAND-CHECKS.md`, run with screen control on the built app. Results are on each line there. No code is left half-done.
- Skills to load first: `ponytail:ponytail`; `computer-use` (the checks); `superpowers:systematic-debugging` (items 1 and 2); `superpowers:verification-before-completion` before calling anything done. Screen control needs the owner's approval again in a new chat: ask for "Tenacity OSS" and full-screen control.
- Fixed this round:
  - The app hung at start after a crash, on macOS's "reopen windows" alert (W74).
  - The app crashed when opened with a file or folder before setup finished (W75).
  - The Markdown extension didn't start in the built app: `@vscode/hubrpc` and `zod` were devDependencies.
  - macOS blocked every webview in the built app, because plain HTTP is refused there (W76).
  - Extensions can be installed again: the app checks Open VSX's own signature (W77).
- Next task, in this order:
  1. **Cancel in 3-button dialogs (possible data loss; cause not proven).** Clicking Cancel in "Save / Don't Save / Cancel" saved the file, and Cancel in the signature prompt installed the extension. A temporary trace in `show_message_box` (`src-tauri/src/services/native_host.rs`) showed the dialog plugin itself returning `Custom("Save")`, so the TypeScript side and our index mapping are fine. But one prompt also answered "Save" with no click from the agent, at the same moment as an input event on the Mac, so someone using the keyboard may explain some of it. Repeat it with nobody at the Mac, clicking Cancel by its accessibility element (`app_click` with `element_index`), then with Escape. If it is real, fix it and add a test; Escape should cancel too (it did nothing in the one try).
  2. **Webviews are still blank** (Markdown preview, probably the extension README too). `index.html` now loads and its service worker registers and activates, but the inner `fake.html` frame is never requested. Suspect: `workerReady` in `src/vs/workbench/contrib/webview/browser/pre/index.html` (about line 277-295) waits for a `controllerchange` event that never arrives or was missed. Not confirmed; check `navigator.serviceWorker.controller` in Safari's Web Inspector on a debug build first.
  3. **Install an extension from the Extensions view** (HAND-CHECKS A3.3). Signature checking is in (W77) and a real install passes through the same installer code from the command line; only the click in the view is unchecked.
  4. Run the `NOT RUN` lines in HAND-CHECKS. B1 needs a `main.py` in `~/tc/py`. The scratch folders `~/tc/a`, `~/tc/b` and `~/tc/py` exist.
  5. Rerun the CI `dmg` workflow by hand. The last run was cancelled because GitHub had no macOS runner free, not by a build error.
  6. When all checks pass: ask the owner about the merge into the main line, then prune merged branches and worktrees.
- Small things seen, not looked into: `out/cli.js` can't find `cliProcessMain.js` in the unbundled app (`src/vs/code/node/cli.ts` line 122-131 picks the bundled path unless `VSCODE_DEV` is set), so CLI commands such as `--install-extension` fail there; the log line `Unexpected response MIME type. Expected 'application/wasm'` (highlighting works); the Welcome page still shows "Connect to…"; the Extensions view says "Marketplace"; `vscode:disconnect` is logged as an unported channel on reload.
- Gate results (2026-12-26, with this round's fixes): typecheck 0; layers OK; compile OK; test-node 10,280 / 0; cargo test 118 + 16 / 0. The start, open-event and transport fixes were also checked in the built app.
- Known and accepted:
  - `pnpm audit`: 2 high in `domutils` (through `node-html-parser`). Not reachable: it passes its own adapter to `css-select`, and the fixed version is an ES-module major.
  - `capabilities/workbench.json` still grants `core:default`; try dropping it with a check of the app.
  - `pnpm run test-build-scripts`: 3 old failures (two import removed `.github` files, one `/private/var` path mismatch). `treeSitterTokenizationFeature.test.ts` can't run (STRIPPED group 4).
  - Running a release app from a new location refuses the old cached `seti.woff` path once at startup.
- Unreviewed [codex] commits: none.
- Open questions (owner):
  - Is the public repository intended now? Turn on private vulnerability reporting in the GitHub settings, which `SECURITY.md` relies on.
  - An Apple Developer ID, for signing and notarization.

Earlier notes (2026-12-16/17, reference only: skip them unless you need the history; the block above is current):
- Noticed: running from a worktree, `seti.woff` is refused (its path points into the main checkout, outside allowed roots); not a 5.1 issue. `pnpm run test-node -- --grep` does not filter (mocha `--delay`).

- Done and reviewed: 3.10 multiple windows (registry, windows own folders, openWindow, per-window events, quit/close veto across windows); 3.12 storage broadcast between windows; 4.1 Rust MessagePort broker; 4.2a extensionHostStarter channel (not registered yet); 4.3 Node MessagePort shim; 4.4 pty host + localPty bridge; 4.5 file watcher in Rust; the 2026-12-06 review fixes (below).
- Gates on `05b7ce8e` (2026-12-16, run one after another): frozen install OK; typecheck 0; layers OK; compile OK; test-node 10,334 / 0 failing; cargo test 101 + 16; build and clippy 0 warnings; extension tests (python, rust, cpp, css, html) pass; pnpm audit 0 critical/high, 1 moderate (glob, dev/test tools only: the fix is glob 14, whose API change would mean rewriting build scripts); cargo audit 0 vulnerabilities, 1 warning (chrono unmaintained, no fix). App checks (trust off for the run, settings restored): ruff/ty/clangd processes run; git, TypeScript (TS server), JSON, CSS, HTML activate; CLI file args open; `-g` with no folder opens without an error; rust-analyzer absent → install hint, no crash loop; untrusted folder → no clangd. Logs: 0 unknown-channel / NotImplemented / bad-frame / unhandled lines ("Canceled: Canceled" at shutdown is upstream noise).
- Branding pass (2026-12-16, on `claude/3.10-windows`): palette of five swatches `#C46535`, `#CB6F44`, `#D28058`, `#D79070`, `#DB9F84`; the dark-theme accent is `#CB6F44`, and buttons use `#B45D31` so white text stays readable. JetBrains Mono (SIL OFL, bundled woff2) is the UI font, file and folder names use the system font, code uses Menlo. `workbench.experimental.modernUI` defaults to false (flat layout). All UI icons are orange, including the title bar and status bar. Fix: built-in extensions are no longer disabled when the app folder itself is opened as an untrusted workspace (`extensionEnablementService.ts`).
- Known errors fixed 2026-12-15 (second round, all merged into claude/3.10-windows; gates: typecheck 0, layers OK, compile OK, test-node 10,334 passing / 0 failing, cargo test 86 + 16, build 0 warnings): the 14 "Extension Gallery Service" failures (root cause: Copilot `defaultChatAgent` leftovers crashed every gallery query at runtime; fix2-gallery), the flaky launch test (test leaked a listener fd to children spawned by other tests; fix2-flaky), follow-ups (a)-(i) and (k) below (fix2-chatpart, fix2-connectors, fix2-hostsvc, fix2-procs, fix2-ipc). Only (j) is open (it belongs to W14/5.1).
- Done 2026-12-16 (all reviewed and merged): 4.2b extension host port (W63); 4.3 shared process (W64; ready timeout, restart on demand capped at 5, crashed child reaped); `externalTerminal` and `extensionhostdebugservice` channels and `getNativeWindowHandle` (W65); pty host `bad frame` (pipe logging was on) and `Unhandled Promise Rejection: Canceled` (requestStore timeout had no rejection handler); uninstall crash from the Copilot `defaultChatAgent` leftover; unused `mcpConnectorsUrl` and two chat settings in layout.ts; dependency audit (1 critical + 35 high + 34 moderate/low cleared through overrides in pnpm-workspace.yaml; serde_json in Cargo.lock); 17 clippy warnings. The flaky-test candidates did not reproduce (165 / 12 / 25 runs under load): run the gates one after another, not in parallel. Still open: WebKit browser tests can't run (bundled Playwright WebKit is the wrong version; Chrome works: `node test/unit/browser/index.js --runList <files> --browser chromium-chrome`); some overrides cross a major version (glob 14, diff 8, katex 0.18, minimatch 11) and dev-only tools the gates don't run (sanity tests, component-explorer, vscode-pr-pinger) are unchecked; shared process gets no `exit` message at quit (W64).
- Done 2026-12-16, second round (all senior-reviewed and merged): 4.7 language extensions (Python Ruff + ty + interpreter picker, rust-analyzer, clangd; servers only in trusted workspaces; `scripts/fetch-python-tools.mjs` + `TENACITY_TOOLS_DIR`); CLI file args open in editors, incl. `--goto` and a running instance (W66); empty-window config omits null `workspace`/`backupPath` (crashed `toWorkspaceIdentifier`); language clients no longer get an extra `--stdio` (all servers rejected it); vscode-languageclient 11 → 12 in six extensions (the audit's minimatch 11 override broke `makeRe` in 11, so file-rename notifications failed in every client). Lesson: unit tests and reviews missed both client bugs; only running the real servers caught them: keep an app check in every language item.
- Review follow-ups (DONE except (j)): (a) layout CHAT_PART removal (~14 files, 600-900 lines, delicate: senior-reviewed item); (b) platform/github `connectors` removal (~10-15 files, 1,500+ lines, mostly deletions); (c) `systemWideKeybindings.specification.md` still mentions the Agents window; (d) killProcess maps every signal except SIGKILL to SIGTERM; (e) url.rs confirm dialog shows control characters from the path (replace with `?`); (f) pty: a crash just before restartPtyHost can fire onPtyHostStart twice; (g) old 12-hex port sockets are never swept; (h) restartPtyHost SIGKILLs without upstream's shutdownAll first (pre-existing); (i) vscode-ipc promise tasks still hold the server, so a never-resolving call keeps it alive after reload; (j) W14 (webviews) must widen the nav guard (lib.rs `on_navigation`) and the ACAO header (protocol.rs) for its loopback origin; (k) `launch::tests::stale_socket_is_replaced` failed once under load in two runs (passes alone): flaky.
- Worktree setup for TS gates (lesson 2026-12-15): a fresh worktree needs the gitignored `.build/typings`, `build/node_modules`, and each `extensions/*/node_modules`, `.vscode/extensions/*/node_modules`, `test/*/node_modules` symlinked from the main checkout; never commit them.
- 2026-12-06 full review (Opus, 6 reviewers): 73 findings, 4 high. Findings: `docs/reviews/2026-12-06/review-R1.md` … `review-R6.md` (R1 Rust core, R2 files/nativeHost/url/workspaces, R3 lifecycle/menubar/pty/exthost/ports, R4 vscode-ipc crate + preload + port shim, R5 security, R6 TS changes vs upstream). Fixers' doc notes: `docs/reviews/2026-12-06/docs-*.md`.
- High findings: (1) vscode-ipc `server.rs:183-189` event subscriptions keep the ChannelServer alive, so they leak on every reload/close; (2) `lib.rs:62` no navigation guard: a top-level https page would get the preload and the whole env; (3) `url.rs:100-119` `tenacity://file/<path>` opens any path without upstream's prompt; (4) the Getting Started walkthrough still shows Copilot steps.
- All four high findings and the Dock Quit bug are fixed. Review fixes DONE 2026-12-15: each branch was finished by a Sonnet developer, reviewed by an Opus senior (fix-lifecycle, fix-files, fix-storage, fix-core and fix-ts needed a follow-up commit), and merged one at a time:
  - `claude/fix-ipc`: vscode-ipc subscription leak, decode depth limit, double decode, stack:null, header error, duplicate request id.
  - `claude/fix-core`: lib.rs nav guard, Dock Quit veto, env vars_os, vscode_hello profile, win32/mobile leftovers.
  - `claude/fix-boot`: launch.rs lock + timeout, path normalize, async vscode-file protocol, allowed roots, ACAO, shell_env.
  - `claude/fix-hostsvc`: url.rs prompt, killProcess pid, pbcopy LANG, trash NsFileManager, triggerPaste, openWindow non-file, open `--`.
  - `claude/fix-files`: read clamp/overflow, trash method, EXDEV rename, workspaces SQLite off main thread, cfg leftovers.
  - `claude/fix-lifecycle`: ask_all quit race, menu with no window, logger/keyboard comments.
  - `claude/fix-procs`: pty on_start after crash, restart cap, writer thread, ext host pid reuse, stale sockets.
  - `claude/fix-storage`: 3.12 onDidChangeStorage broadcast (W52).
  - `claude/fix-ts`: R6 findings (Copilot walkthrough, About dialog, chat leftovers, restored tests, branding).
- Worktrees for these branches: `.claude/worktrees/fix-<name>`. Agent worktrees can't `git reset --hard` (a hook blocks it), so the lead creates them with `git worktree add .claude/worktrees/fix-x -b claude/fix-x claude/3.10-windows`.
- Not done: the Cloudflare `security-audit` skill run was stopped before it finished (R5 is a manual audit against the same checklist). `cargo audit` is installed now.
- Branch cleanup waits until the project is finished (decision 2026-12-15). This round's branches: `claude/4.2b-exthost-port`, `claude/4.3-shared-process`, `claude/fix3-*`, `claude/fix4-*` (all merged; worktrees under `.claude/worktrees/`).
- Branches (2026-12-15): 93 local branches / 87 worktrees, 83 fully merged into claude/3.10-windows. Cleanup comes after the project is finished. Safe cleanup: remove the merged ones' worktrees, then `git branch -d` (refuses unmerged); leave the remote branches.
- Housekeeping: drop the stale stash "wip: telemetry/experiments strip" and prune about 70 finished agent worktrees and branches (confirm with the project lead first).

## Template for "Now" (copy, fill every line)

```
- Updated: <date> by <agent/model>
- Branch / last green commit: <branch> <sha>
- Current item: <ROADMAP id> — <done | in progress on wip/<name> | blocked>
- What I did: <one line per commit: sha + what>
- Checklist ("Before you say done" in AGENTS.md): <each line answered>
- Gate results: typecheck <n>; layers <ok/fail>; compile <ok/fail>; test-node <passing>/<failing, which>
- Next task: <ROADMAP id + first concrete step>
- Unreviewed [codex] commits: <shas>
- Open questions / Blocked / Noticed: <...>
```

## Log

- 2026-12-05 (evening), Claude: open decisions answered; dead-code cleanup; Level 2 gate passed; next was Level 3. Superseded by the entry above.
- 2026-12-05 (afternoon), Claude: ROADMAP 2.1-2.7 done (tracer fixes, nativeHost, userDataProfiles,
  workspaces, keyboardLayout, menubar); docs `07c652da`. Superseded by the entry above.
- 2026-12-05, Claude (previous "Now"): ROADMAP Level 1 and step 4 (branding) done and merged
  (`6fe764a8`), AI dependencies removed; gates green; next was 2.1. Superseded by the entry above.
- 2026-12-02, Claude (previous "Now"): next task was Codex C1 (= ROADMAP
  1.4a) with half-done work on `wip/telemetry-strip`; then 1.4b-1.5b and Level 2. Gates then: typecheck 0,
  layers OK, compile OK, test-node 11282 passing / 14 known failures. Last safe tag
  `safe/2026-12-02-opus`. Superseded by the 2026-12-05 entry above.
- 2026-12-02, Claude: strip made green (typecheck 59 → 0, `408a86ca`); Settings Sync, Cloud Changes,
  dataChannel/share/meteredConnection/emergencyAlert, Electron update services, process explorer
  removed (`9411f9e6`, `6d30077b`, `ba5a7edc`); docs for "continue", model rules, strip conventions,
  exact directions for 1.4/1.5, AGENTS.md for Codex.
