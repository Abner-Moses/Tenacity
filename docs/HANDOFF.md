# HANDOFF: where the last agent stopped

Every agent (Claude or Codex) reads this first and rewrites the "Now" section before it stops,
even mid-item. Keep it short and factual. Older entries move to "Log" (newest first, one paragraph
each). The plan itself lives in `docs/ROADMAP.md`; don't duplicate it here.

## Now

- **Updated:** 2026-12-05 (evening) by Claude (Opus 5.5 lead; Sonnet developers, Opus 5.5 seniors, Haiku writer).
- **Branch / last green commit:** `claude/great-johnson-yfcc6q`, code at `c8b6c781` + follow-ups, plus this docs commit.
- **Current item:** owner-requested dead-code cleanup: done. ROADMAP 2.9 (Level 2 gate) is next.
- **What I did:** owner answered all open questions (`docs/DECISIONS.md`, 2026-12-05 rows). Deleted, each
  reviewed by an Opus senior: Settings Sync leftovers (23e98cd6); 13 built-in extensions (62d5b03a, lockfile
  after `pnpm install`); Markdown rich-link cards + `linkPresentation` API (d7683bd1) with commit-link opening
  kept (11a317a2); policy plumbing (89e41670) and `PolicyConfiguration` (77e71dbe); Copilot mission control,
  agents-window leftovers, `policyFile` (511c62cb, fix 1b00cc5e, test restored 4e6452b3); sessions-window
  mode (e8eea203) and its dead `when` clauses. Details: `docs/STRIPPED.md` log.
- **Gate results:** typecheck 0; layers OK; compile OK; test-node 10,371 passing, 14 failing (known "Extension
  Gallery Service"); cargo test 26 passed; tracer 0 `NotImplemented`.
- **Next task:** ROADMAP 2.9 (brief there), best done by hand. 2026-12-05 night: Accessibility works, but the
  scripted run failed. Even with `tenacity` frontmost, keystrokes did not reach the webview (Cmd+P opened no
  Quick Open), and `System Events` `click at` failed with -25208. Possible real bug: the window may not take
  keyboard focus when activated programmatically (unbundled binary). Check by hand whether typing works
  without a click first. Scripts must check the frontmost app before every key (an unchecked run once typed
  into another app). Gates on `63347bf7` that night: typecheck 0, layers OK, compile OK, test-node 10,371 / 14 known.
- **Unreviewed `[codex]` commits:** none.
- **Open questions for the owner:** none.
- **Active work (claims):** none. **Blocked:** 2.9 waits for the Accessibility permission.
- **Last safe tag:** `safe/2026-12-05-opus`. Recovery: `docs/RECOVERY.md`.
- **Lessons:** in agent worktrees the shared `node_modules` symlink gives ~212 baseline typecheck errors (missing
  `electron` types). Agents must diff against a baseline (`comm -13 before after`), never filter by the word
  "electron": that hid real errors in `electron-*` folders once. A worktree with no changes is deleted when its
  agent stops; re-hire instead of resuming.
- **Noticed (not done):** `PartGrid` (`partGrid.ts`, `partGridDnd.ts`, `editorParts`) has no entry point now
  (sessions-only); the keybinding alias mechanism has no registrants; `IPolicyService` constructor params on
  `ConfigurationService`/`WorkspaceService` are unused (6 call sites); optional test adaptations: GitHub
  request-priority IPC test, a generic `storageDataCleaner` test; `gettingStarted.css` comments and
  `sessionArtifactOpenTelemetry.ts` still mention the Agents window; the `keyboardLayout` unit test calls TIS
  off the main thread; the renderer asks for `externalTerminal` (no ROADMAP item yet).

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

- 2026-12-05 (afternoon), Claude: ROADMAP 2.1-2.7 done (tracer fixes, nativeHost, userDataProfiles,
  workspaces, keyboardLayout, menubar); docs `07c652da`. Superseded by the entry above.
- 2026-12-05, Claude (previous "Now"): ROADMAP Level 1 and step 4 (branding) done and merged
  (`6fe764a8`), AI dependencies removed; gates green; next was 2.1. Superseded by the entry above.
- 2026-12-02, Claude (end of the owner's weekly budget, previous "Now"): next task was Codex C1 (= ROADMAP
  1.4a) with half-done work on `wip/telemetry-strip`; then 1.4b-1.5b and Level 2. Gates then: typecheck 0,
  layers OK, compile OK, test-node 11282 passing / 14 known failures. Last safe tag
  `safe/2026-12-02-opus`. Superseded by the 2026-12-05 entry above.
- 2026-12-02, Claude: strip made green (typecheck 59 → 0, `408a86ca`); Settings Sync, Cloud Changes,
  dataChannel/share/meteredConnection/emergencyAlert, Electron update services, process explorer
  removed (`9411f9e6`, `6d30077b`, `ba5a7edc`); docs for "continue", token rules, strip conventions,
  exact directions for 1.4/1.5, AGENTS.md for Codex.
