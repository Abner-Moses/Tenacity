# HANDOFF: where the last agent stopped

Every agent (Claude or Codex) reads this first and rewrites the "Now" section before it stops,
even mid-item. Keep it short and factual. Older entries move to "Log" (newest first, one paragraph
each). The plan itself lives in `docs/ROADMAP.md`; don't duplicate it here.

## Now

- Updated: 2026-12-17 by Claude (Opus lead). The owner asked to stop for today; nothing is running, no agent processes left.
- Branch / last green commit: `claude/6.2-python` 304e32e2 (pushed). It stacks: `claude/3.10-windows` (Levels 3-4) → `claude/5.1-webviews` (5.1) → 6.2 Python, 7.1 updater, 3.6 keychain. The main line `claude/great-johnson-yfcc6q` gets all of it only after the owner's hand checks (merge order: 3.10, 5.1, then this branch).
- Current items:
  - 6.2 Python: code DONE and merged (run file, debugpy, pytest, review fixes). Tick after HAND-CHECKS B1.
  - 7.1/7.2 updater: DONE (W68).
  - 3.6 keychain: DONE and merged (W69): Rust `encryption` channel, one process-wide key in the Keychain ("Tenacity OSS Safe Storage"; dev builds "Tenacity OSS Dev Safe Storage"), values `v1:` + base64(nonce + AES-256-GCM). Not yet run against the real Keychain: HAND-CHECKS B2.
  - 8.1/8.2 packaging: IN PROGRESS on `claude/8.2-bundle` (not merged; on top of `claude/8.1-stage`). Done there: staging script, Node 24 fetch with pinned sha256, Rust finds `Contents/Resources/{app,node,tools}`, all 8 senior-review fixes (f8f14d46, 9897921f, a93c9fcb: `extensions` package staged so tsserver ships; release picks workbench-dev.html + cssModules when the bundled css is missing; hoisted links merged; `.modules.yaml`/lock files and node-gyp leftovers removed; non-darwin ripgrep dropped, 818 MB; env overrides debug-only). Not done: `cargo tauri build` never completed (stopped at the owner's request), the 8.3 CI job isn't written.
- Gate results on `claude/6.2-python` before the 3.6 merge (tester, one after another): typecheck 0; layers OK; compile OK; test-node 10,334 passing / 0 failing; cargo test 128 / 0; build and clippy 0 warnings; python extension tests 13/13. After the 3.6 merge: cargo test 131 / 0, clippy 0. Not run: the app check (Python extension activating in exthost.log, ruff/ty processes, pytest discovery) — run it first next session.
- Next task (agents), in order:
  1. App check on `claude/6.2-python`: brief in the tester prompt pattern: scratch `uv init` project with pytest + debugpy, `"security.workspace.trust.enabled": false` in `<appdata>/tenacity-oss-dev/User/settings.json`, run with `VSCODE_APPDATA=<scratch>/appdata`, check `ps` for `ruff server`/`ty server`, grep exthost.log for the python extension's activation.
  2. 8.2 on `claude/8.2-bundle` (worktree `.claude/worktrees/8.2-bundle`, tauri-cli 2 installed): `node scripts/stage-resources.mjs`; confirm `grep -rl "Users/" .build/stage --exclude-dir=out` is empty; `cargo tauri build --bundles app,dmg`; check sizes and that `app/node_modules` symlinks survive; launch the release binary with its own VSCODE_APPDATA on a scratch folder (workbench loads, no `[renderer]` errors, `ps` shows `Contents/Resources/node/bin/node` as the extension host); `open "tenacity://file/<x>"` reaches the app. Then the 8.3 CI job (`.github/workflows/macos.yml`: build the dmg on `workflow_dispatch` and `v*` tags only; private repo bills macOS at 10x). Add WORKAROUNDS rows when merging: S3 done text (+ `TENACITY_APP_ROOT`/`TENACITY_NODE` ignored in release), and a new row "the .app ships unbundled out/ and runs workbench-dev.html + cssModules (chosen when `workbench.desktop.main.css` is absent) until a gulp bundle step exists". Senior review, merge into `claude/6.2-python`.
  3. After that, Level 9 is done, so the finish line in CLAUDE.md: the owner's ultrareview, then the open-source sanitizer and packaging docs.
- Next task (owner): `docs/HAND-CHECKS.md`: part A and B on `claude/6.2-python` (all of Levels 3-7 are in it), part C once 8.2 produces a .dmg.
- Unreviewed [codex] commits: none.
- Open questions: none. Decided today: keychain uses security-framework + aes-gcm (DECISIONS 2026-12-17).
- Noticed: the macOS app menu has no update items (upstream adds them; W68 notes it). An unsigned dev build asks for Keychain access once per rebuild. Another session left `./target/debug/tenacity` (a 5.1 preview check) running for hours, which blocked other agents' app runs: always run with your own `VSCODE_APPDATA`.

Earlier notes (2026-12-16/17, kept for reference; the block above is current):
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
