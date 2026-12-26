# HANDOFF: where the last agent stopped

Every agent (Claude or Codex) reads this first and rewrites the "Now" section before it stops,
even mid-item. Keep it short and factual. Older entries move to "Log" (newest first, one paragraph
each). The plan itself lives in `docs/ROADMAP.md`; don't duplicate it here.

## Now

- Updated: 2026-12-26 (evening) by Claude (Opus 5.6 lead).
- Where to work: the worktree `.claude/worktrees/final` (branch `claude/9-final`; it has a real `node_modules` and the last build in `target/release/bundle/macos/Tenacity.app`). Push it with `git push origin claude/9-final:claude/6.2-python`. The main line `claude/great-johnson-yfcc6q` gets it only when the owner agrees.
- Active work: nobody, and no open item for an agent. Codex: start new items from `docs/BRANCHES.md` "Current base", never on Claude's branch.
- Current item: none. The GUI checks in `docs/HAND-CHECKS.md` are done; only the `OWNER` lines are left. No code is left half-done.
- Skills to load first: `ponytail:ponytail`; `computer-use` (the checks); `superpowers:systematic-debugging` for anything that fails; `superpowers:verification-before-completion` before calling anything done. Screen control needs the owner's approval in a new chat: ask for "Tenacity" (`com.continuum.tenacity`), the renamed app.
- Done this round:
  - Webviews render: Markdown preview and extension README checked in a copy of the built app (W78). To debug a webview, copy the .app to a scratch folder, remove the CSP line from its `pre/index.html`, and `fetch` log lines to a small server on `http://log.localhost:<port>`.
  - Cancel in 3-button dialogs: not reproduced. Two Cancel clicks kept the edit and left the file alone; Don't Save discarded the edit. No code changed.
  - Product renamed from Tenacity OSS to Tenacity, internal names included (DECISIONS 2026-12-26). Old data folders are left in place and unused.
  - Bugs the checks found, all fixed and seen working: debugging never started (a telemetry service registered only in the web build); the Testing view never listed a test (NUL in the test ids); Select Interpreter offered only `.venv` and `venv`; the app forgot its windows on quit (W51: now `<userData>/windows.json`, written on focus changes, window close and quit); the `tenacity://` warning was a detached system dialog; a missing debugpy blocked later debug starts.
  - Found with full-screen control, fixed and seen working: the title bar could not move or zoom the window (W80); WebKit's "Reload" menu covered ours (W79); a folder opened by macOS (Finder, Dock, `open`) kept a trailing slash and so missed its unsaved edits, tabs and trust; File > New Window did nothing with no window open.
  - The `tenacity` shell command could not be installed from the built app: its script was not staged. Fixed; the script was tested through a link in a scratch folder, not through the Command Palette (that writes to `/usr/local/bin`).
  - Docs rewritten for readers: `docs/README.md` (index), `USING`, `DEVELOPING`, `ARCHITECTURE`, `PLAN`. The setup, tracer, channel and gotcha sections of CLAUDE.md moved there.
- Next task, in this order:
  1. Owner: the `OWNER` lines in HAND-CHECKS, and turn on private vulnerability reporting (repository Settings > Security): `SECURITY.md` sends people there and it is off.
  2. Ask the owner about the merge into the main line, then prune merged branches and worktrees.
- Small things seen, not looked into: `out/cli.js` can't find `cliProcessMain.js` in the unbundled app (`src/vs/code/node/cli.ts` line 122-131 picks the bundled path unless `VSCODE_DEV` is set), so CLI commands such as `--install-extension` fail there; the log line `Unexpected response MIME type. Expected 'application/wasm'` (highlighting works); the Welcome page still shows "Connect to…"; the Extensions view says "Marketplace"; `vscode:disconnect` is logged as an unported channel on reload.
- Gate results (2026-12-26, all fixes in): typecheck 0; layers OK; compile OK; test-node 10,280 / 0 (run with `--workers 4`, which takes seconds); Python extension tests 13 / 0; cargo test 122 + 16 / 0; clippy 0 warnings; the .app and .dmg build. CI on `c824fe50`: the `rust` and `dmg` jobs pass (run 51947170763).
- Known and accepted:
  - `pnpm audit`: 2 high in `domutils` (through `node-html-parser`). Not reachable: it passes its own adapter to `css-select`, and the fixed version is an ES-module major.
  - `capabilities/workbench.json` still grants `core:default`; try dropping it with a check of the app.
  - `pnpm run test-build-scripts`: 3 old failures (two import removed `.github` files, one `/private/var` path mismatch). `treeSitterTokenizationFeature.test.ts` can't run (STRIPPED group 4).
  - Running a release app from a new location refuses the old cached `seti.woff` path once at startup.
- Unreviewed [codex] commits: none.
- Open questions (owner):
  - `LICENSE.txt` line 3 still says "Continuum (Tenacity OSS)"; agents may not edit that file.
  - Is the name Tenacity free to use? An audio editor may already have it (not checked).
  - Is the public repository intended now? Turn on private vulnerability reporting in the GitHub settings, which `SECURITY.md` relies on.
  - An Apple Developer ID, for signing and notarization.

Still open from earlier rounds:
- The `security-audit` skill was never run to the end; the 2026-12-06 review (`docs/reviews/`) covered its checklist by hand.
- The unit tests can't run in WebKit: the bundled Playwright WebKit is the wrong version. In Chrome they do:
  `node test/unit/browser/index.js --runList <files> --browser chromium-chrome`.
- Some dependency overrides in `pnpm-workspace.yaml` cross a major version (glob 14, diff 8, katex 0.18, minimatch 11). The
  tools the gates don't run (component explorer, `vscode-pr-pinger`) were not checked with them.
- Unit tests and reviews missed two language-client bugs that only the real servers showed: include a check in the running
  app with every language change.
- Branches and worktrees: prune the merged ones after the merge into the main line (`git branch -d` refuses unmerged work).

Older notes are in git: `git show 17830e93:docs/HANDOFF.md`.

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

One line per round, newest first.

- 2026-12-26, Claude: Electron removed, product renamed, all checks on the running app done, docs rewritten.
- 2026-12-17, Claude: updater, keychain, Python support, webviews.
- 2026-12-16, Claude: extension host, shared process, language extensions, new colours and fonts.
- 2026-12-15, Claude: all findings of the 2026-12-06 review fixed.
- 2026-12-05, Claude: strip finished; first usable window.
- 2026-12-02, Claude: tree compiles after the strip; last safe tag then `safe/2026-12-02-opus`.
