# HANDOFF: where the last agent stopped

Every agent (Claude or Codex) reads this first and rewrites the "Now" section before it stops,
even mid-item. Keep it short and factual. Older entries move to "Log" (newest first, one paragraph
each). The plan itself lives in `docs/ROADMAP.md`; don't duplicate it here.

## Now

- **Updated:** 2026-12-06 by Claude (Opus 5.5 lead; Sonnet developers, Opus 5.5 seniors, Haiku scouts/writers, all in parallel worktrees).
- **Branch / last green commit:** `claude/3.1-dialogs` (item branch for Level 3), merged into `claude/great-johnson-yfcc6q` after the gates.
- **Current item:** ROADMAP 3.1-3.9 code done (3.6 is Codex's). Owner checks pending: the "Step 6 checklist" in `docs/AUDIT.md`; 3.8/3.9 are tested only after Level 8 packaging (owner, 2026-12-06).
- **What I did:** 3.1 native dialogs (`tauri-plugin-dialog`, W38); 3.2 accelerator keys + Cmd+Q as a normal item through the veto (W39); 3.3 Open Recent filled natively, opened folder added (W41); 3.4 `backupPath` (W40); 3.5 quit/close/reload/Open Folder/relaunch veto with a ready check (`services/lifecycle.rs`, W42); 3.7 single instance over `<userData>/tenacity.sock` (`launch.rs`, W43) and install/uninstall shell command (`resources/darwin/bin/tenacity`, W44); 3.8 `tenacity://` URLs (`services/url.rs`, `src-tauri/Info.plist`, W46) using new `ChannelServer::call` (W47); 3.9 Finder/Dock open-file (`services/open_files.rs`, `fileAssociations` rank Alternate, W45). Every change reviewed by an Opus senior; all review findings fixed.
- **Gate results:** cargo test all pass; cargo build 0 warnings; typecheck 0, layers OK, compile OK, test-node 10,371 passing + the 14 known failures (TypeScript unchanged since); tracer 0 `NotImplemented` (remaining renderer errors are Level 4 channels: localPty, extensionHostStarter, utilityProcessWorker, externalTerminal).
- **Next task:** ROADMAP 3.10 (multiple windows). Brief: `docs/briefs/3.10.md` if present, else re-scout: every "one window / id 1 / label main" assumption (W24) in `src-tauri/src` (native_host WINDOW_ID, ipc `Servers`/`Renderer`, `Main.folder`, lifecycle, url, menubar, launch). Design: one window registry in `ipc.rs` (label `window-<id>` -> id, folder, renderer channel, ChannelServer), `open_window(app, folder)` extracted from `lib.rs` setup. Then 3.11 (owner runs the Step 6 checklist).
- **Unreviewed `[codex]` commits:** none.
- **Open questions for the owner:** none.
- **Active work (claims):** none. **Blocked:** none.
- **Last safe tag:** `safe/2026-12-05-opus`. Recovery: `docs/RECOVERY.md`.
- **Lessons:** owner rule 2026-12-05: always 5-10 small parallel agents (scouts write briefs to files, developers implement one slice each, seniors review, testers run gates, writers do docs); the lead never scouts or bulk-edits. Worktree agents must bring their worktree to the item branch first (`git merge --ff-only <branch>`; a hook may block `git reset --hard`). An agent stopped by the usage limit loses its worktree: re-brief it from the branch tip. Senior reviews caught real bugs every round (Cmd+Q skipping the veto, hangs, races): never skip them.
- **Noticed (not done):** files dropped before the workbench connects are lost (W45); same-folder check in `launch` compares paths literally; `ChannelServer::call` sends no `PromiseCancel` (W47); older notes: `PartGrid` dead code, unused `IPolicyService` params, `keyboardLayout` test calls TIS off the main thread.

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

- 2026-12-05 (evening), Claude: owner decisions answered; dead-code cleanup; Level 2 gate passed; next was Level 3. Superseded by the entry above.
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
