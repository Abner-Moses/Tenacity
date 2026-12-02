# HANDOFF: where the last agent stopped

Every agent (Claude or Codex) reads this first and rewrites the "Now" section before it stops,
even mid-item. Keep it short and factual. Older entries move to "Log" (newest first, one paragraph
each). The plan itself lives in `docs/ROADMAP.md`; don't duplicate it here.

## Now

- **Updated:** 2026-12-02 by Claude (Opus 5.5), end of the owner's weekly budget.
- **Branch / last green commit:** `claude/great-johnson-yfcc6q`. All four gates green.
- **Next task:** Codex → `docs/CODEX-ROADMAP.md` C1 (= ROADMAP 1.4a); Claude → ROADMAP Level 2 (step 5 tracer) once Part A is done.
  C1 is telemetry and experiments. Half-done work is on
  branch `wip/telemetry-strip`: `git fetch origin wip/telemetry-strip && git stash apply FETCH_HEAD`.
  About 10 typecheck errors are left; the fix for each is written in ROADMAP 1.4a.
- **After that:** 1.4b accounts → 1.4c policy → 1.4d 1DS deps → 1.5a update UI → 1.5b remote UI →
  Level 2 (step 5 tracer: run the app, port what it reports missing).
- **Gate results at last commit:** typecheck 0; layers OK; compile OK; test-node 11282 passing,
  14 failing (all "Extension Gallery Service", known).
- **Unreviewed `[codex]` commits:** none yet.
- **Open questions for the owner:** (1) is the inert `window.*LinkPresentation*` no-op fine, or should the
  markdown rich-link code go too? (2) remove the leftover `isMachineScoped` /
  `ExtensionInstallSource.SETTINGS_SYNC` now or later?
- **Active work (claims, see `docs/BRANCHES.md`):** none.
- **Review findings for Codex:** none.
- **Blocked:** none.
- **Last safe tag:** `safe/2026-12-02-opus` (`f1317079`). Recovery: `docs/RECOVERY.md`.
- **Noticed (not done, out of scope for now):** `openAgentsWindow` / `showAgentsLauncher` stubs in
  `src/vs/workbench/test/electron-browser/workbenchTestServices.ts`; ESLint was not run on the strip
  changes (`npx eslint` fetched a mismatched version; use the repo's own `pnpm exec eslint`).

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

- 2026-12-02, Claude: strip made green (typecheck 59 → 0, `408a86ca`); Settings Sync, Cloud Changes,
  dataChannel/share/meteredConnection/emergencyAlert, Electron update services, process explorer
  removed (`9411f9e6`, `6d30077b`, `ba5a7edc`); docs for "continue", token rules, strip conventions,
  exact directions for 1.4/1.5, AGENTS.md for Codex.
