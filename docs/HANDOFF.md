# HANDOFF: where the last agent stopped

Every agent (Claude or Codex) reads this first and rewrites the "Now" section before it stops,
even mid-item. Keep it short and factual. Older entries move to "Log" (newest first, one paragraph
each). The plan itself lives in `docs/ROADMAP.md`; don't duplicate it here.

## Now

- Updated: 2026-12-26 (night) by Claude (Opus 5.6 lead).
- Where to work: a new branch from the main line, `claude/great-johnson-yfcc6q`, which has everything.
- Active work: nobody. Codex: merge the main line into `codex/main` first (`docs/BRANCHES.md` "Keeping Codex current"); it is far behind.
- Current item: none. No code is left half-done.
- Skills to load first: `ponytail:ponytail`; `computer-use` (the checks); `superpowers:systematic-debugging` for anything that fails; `superpowers:verification-before-completion` before calling anything done. Screen control needs the owner's approval in a new chat: ask for "Tenacity" (`com.continuum.tenacity`).
- Done this round:
  - Audit of the whole program (`docs/simplify/`), then its first round: about 85,000 lines fewer, the Rust main process split by feature, no Electron archive code left.
  - `docs/FEATURES.md`: every feature folder, what it needs, what needs it, how to remove it.
  - Fixed, all older than this round: no syntax highlighting in the built app (its engines were looked up in `node_modules.asar.unpacked`; the cause of the `application/wasm` log line); saved tabs did not come back (every window got an empty `filesToOpenOrCreate`); files opened while a window loads were lost; dead "Connect to…" link on the Welcome page.
- Next task, in this order:
  1. ROADMAP Level 10, the open rows of `docs/simplify/README.md`: 6 (usage reporting in built-in extensions), 9 (diagnostics service), 2 (OAuth client), 8 (Monaco as a product), 10 (GPU renderer). One branch each.
  2. Small bugs from the audit: settings link in `extensionsActions.ts` (stray `}`), `return` for `continue` in `jsonValidationExtensionPoint.ts`, unescaped name in `notebookInlineVariables.ts`, git's calls to missing `_chat.*` / `_aiEdits.*` commands.
  3. The `NOT RUN` checks in HAND-CHECKS "Second round".
  4. Owner: the `OWNER` lines in HAND-CHECKS, private vulnerability reporting (repository Settings > Security; `SECURITY.md` sends people there), then the release list in `docs/PLAN.md` "Before a release".
- Small things seen, not looked into: `out/cli.js` can't find `cliProcessMain.js` in the unbundled app, so CLI commands such as `--install-extension` fail; the Extensions view says "Marketplace"; `vscode:disconnect` is logged as an unported channel on reload; the hygiene check fails (1,369 lines, mostly fonts read as text and headers on our own files); 12 browser tests fail in Chrome, as they did before this round (no gate runs them).
- Gate results (2026-12-26, all fixes in): typecheck 0; layers OK; compile OK; test-node 9,876 / 0 (fewer than before: tests of removed code went with it); build tests 834 / 0; cargo test 117 + 20 / 0; clippy 0 warnings; the .app and .dmg build. A fresh clone installs with `--frozen-lockfile` and compiles. CI on `f76fe1f0`: `rust` passes; `dmg` was not run (it starts only by hand or on a tag).
- Known and accepted:
  - `pnpm audit`: 2 high in `domutils` (through `node-html-parser`). Not reachable: it passes its own adapter to `css-select`, and the fixed version is an ES-module major.
  - `capabilities/workbench.json` still grants `core:default`; try dropping it with a check of the app.
  - `treeSitterTokenizationFeature.test.ts` can't run (STRIPPED group 4).
  - Running a release app from a new location refuses the old cached `seti.woff` path once at startup.
- Unreviewed [codex] commits: none.
- Open questions (owner):
  - Delete the unfinished command line (about 1,900 lines), the component explorer (11,400) and the GitHub client (20,900 plus tests; only the "Performance Issue" search uses it)? Recommended: yes to all.
  - `LICENSE.txt` line 3 still says "Continuum (Tenacity OSS)"; agents may not edit that file.
  - Is the name Tenacity free to use? An audio editor may already have it (not checked).
  - Is the public repository intended now? Turn on private vulnerability reporting in the GitHub settings, which `SECURITY.md` relies on.
  - An Apple Developer ID, for signing and notarization.

Still open from earlier rounds:
- The `security-audit` skill was never run to the end; the 2026-12-06 review (`docs/reviews/`) covered its checklist by hand.
- The unit tests can't run in WebKit: the bundled Playwright WebKit is the wrong version. In Chrome they do:
  `node test/unit/browser/index.js --runList <files> --browser chromium-chrome`.
- Some dependency overrides in `pnpm-workspace.yaml` cross a major version (glob 14, diff 8, katex 0.18, minimatch 11). The
  component explorer, which the gates don't run, was not checked with them.
- Unit tests and reviews missed two language-client bugs that only the real servers showed: include a check in the running
  app with every language change.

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

- 2026-12-26, Claude: whole-program audit and first simplify round, three older bugs fixed, feature map written.
- 2026-12-26, Claude: Electron removed, product renamed, all checks on the running app done, docs rewritten.
- 2026-12-17, Claude: updater, keychain, Python support, webviews.
- 2026-12-16, Claude: extension host, shared process, language extensions, new colours and fonts.
- 2026-12-15, Claude: all findings of the 2026-12-06 review fixed.
- 2026-12-05, Claude: strip finished; first usable window.
- 2026-12-02, Claude: tree compiles after the strip; last safe tag then `safe/2026-12-02-opus`.
