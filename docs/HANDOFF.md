# HANDOFF: where the last agent stopped

Every agent (Claude or Codex) reads this first and rewrites the "Now" section before it stops,
even mid-item. Keep it short and factual. Older entries move to "Log" (newest first, one paragraph
each). The plan itself lives in `docs/ROADMAP.md`; don't duplicate it here.

## Now

- **Updated:** 2026-12-05 by Claude (Opus 5.5 lead, with Sonnet/Haiku subagents).
- **Branch / last green commit:** `claude/great-johnson-yfcc6q` after the `--no-ff` merge of
  `claude/L1-strip-finish`.
- **Current item:** ROADMAP Level 1 and PLAN step 4 (branding): done.
- **What I did:**
  - `9b1cab4b` 1.4a telemetry, experiments, surveys, workspace tags removed.
  - `0c55ab98` 1.4b default account, account policy gate, managed-settings UI removed.
  - `fce79080` 1.4c policy implementations and `@vscode/policy-watcher` removed.
  - `90254167` 1.4d 1DS deps removed; `c8ee972c` lockfile.
  - `3e63c6aa` 1.5b remote UI (`contrib/remote`) deleted; `IRemoteAgentService`, `platform/remote`, `services/remote` kept.
  - `0f69af51` 1.5a update UI reduced to "Check for Updates..." (W30); `e906c0f2` orphaned update media.
  - `31d2f9bf` `@microsoft/copilot-sdk` removed; `534eb304` leftover AI devDependencies removed
    (1.6 had been ticked too early).
  - Step 4: `6ec114d9` user-visible strings say Tenacity OSS; `53ea66cb` Copilot versions out of About;
    `5ed94db9` Copilot product fields; `0fd597d8` dev user-data folder `code-oss-dev` -> `tenacity-oss-dev`
    (TS + Rust; also `.vscode-oss-dev` -> `.tenacity-oss-dev`); `f2aca31b`, `19714db2` review fixes
    (nls keys restored; links to code.visualstudio.com docs keep "VS Code").
  - Left on purpose: theme IDs, extension-author schema text, the `Code - OSS Dev` fallback in
    `product.ts`, comments, license files. `scripts/code-oss-launcher` still mentions code-oss-dev.
- **Gate results:** typecheck 0; layers OK; compile OK; test-node ~10.6k passing, 14 failing (all
  "Extension Gallery Service", known); cargo test 19 passed.
- **Next task:** ROADMAP 2.1: run the tracer on the stripped workbench (`pnpm run compile`,
  `cargo build -p tenacity`, open a folder, read the log, port the first missing method).
  Codex: next unticked item in `docs/CODEX-ROADMAP.md` (C1-C6 were done by Claude).
- **Unreviewed `[codex]` commits:** none.
- **Open questions for the owner:** (1) is the inert `window.*LinkPresentation*` no-op fine, or should the
  markdown rich-link code go too? (2) remove the leftover `isMachineScoped` /
  `ExtensionInstallSource.SETTINGS_SYNC` now or later?
- **Active work (claims, see `docs/BRANCHES.md`):** none.
- **Review findings for Codex:** none.
- **Blocked:** none.
- **Last safe tag:** `safe/2026-12-02-opus` (`f1317079`). Recovery: `docs/RECOVERY.md`.
- **Noticed (not done):** `policiesData` plumbing in window/shared-process config still exists;
  extensions that contribute views to the `remote` view container no longer show them; some
  GitHub-service tests of default-account behaviour were removed (kept-behaviour ones restored);
  `getWorkbenchMissionControlOptions` is still in `githubCredentialProvider.ts`; `FilePolicyService`
  survives only as a test helper (`platform/policy/test/common/filePolicyService.ts`);
  `openAgentsWindow` / `showAgentsLauncher` stubs in `workbenchTestServices.ts`.
- **Process lesson:** agent worktrees (`isolation: "worktree"`) start from `claude/great-johnson-yfcc6q`,
  not from the lead's branch. See `docs/BRANCHES.md`.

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

- 2026-12-02, Claude (end of the owner's weekly budget, previous "Now"): next task was Codex C1 (= ROADMAP
  1.4a) with half-done work on `wip/telemetry-strip`; then 1.4b-1.5b and Level 2. Gates then: typecheck 0,
  layers OK, compile OK, test-node 11282 passing / 14 known failures. Last safe tag
  `safe/2026-12-02-opus`. Superseded by the 2026-12-05 entry above.
- 2026-12-02, Claude: strip made green (typecheck 59 → 0, `408a86ca`); Settings Sync, Cloud Changes,
  dataChannel/share/meteredConnection/emergencyAlert, Electron update services, process explorer
  removed (`9411f9e6`, `6d30077b`, `ba5a7edc`); docs for "continue", token rules, strip conventions,
  exact directions for 1.4/1.5, AGENTS.md for Codex.
