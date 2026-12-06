# HANDOFF: where the last agent stopped

Every agent (Claude or Codex) reads this first and rewrites the "Now" section before it stops,
even mid-item. Keep it short and factual. Older entries move to "Log" (newest first, one paragraph
each). The plan itself lives in `docs/ROADMAP.md`; don't duplicate it here.

## Now

Updated 2026-12-06 by Claude (Opus lead).

- Branch: `claude/3.10-windows` (tip after this docs commit). It holds 3.10 slices 1-4 plus all Level 4 work below; the main line `claude/great-johnson-yfcc6q` has the Level 4 Rust/Node slices but not 3.10 yet. Merge 3.10 into the main line after the owner's hand checks pass.
- Done and reviewed: 3.10 multiple windows (registry, windows own folders, openWindow, per-window events, quit/close veto across windows); 4.1 Rust MessagePort broker; 4.2a extensionHostStarter channel (not registered yet); 4.3 Node MessagePort shim; 4.4 pty host + localPty bridge; 4.5 file watcher in Rust.
- Gates on the combined tree: see the commit message of this docs commit.
- Owner hand checks (scripted keystrokes don't reach the webview):
  1. File > New Window opens an empty window; open a different folder there; Reload keeps each window's folder.
  2. `tenacity <folder>` focuses the window that has it; another folder opens a new window. Dropping a folder on the Dock icon opens a new window.
  3. Close Folder empties only the calling window.
  4. Two windows with unsaved edits, Cmd+Q: each asks in turn; Cancel in either keeps both open.
  5. Close a background window with an unsaved edit: only it asks.
  6. Close the last window: the app stays in the Dock; a Dock click opens an empty window. Also try Quit from the Dock menu with a dirty editor (it may skip the save prompt).
  7. Menu bar follows the focused window; maximize/full-screen affects only that window.
  8. Create and delete a file in the open folder from Finder: the explorer updates.
  9. Open a terminal (Ctrl+`): a shell starts, typing echoes; the profile dropdown lists zsh/bash; Developer: Restart Pty Host works.
- Next task: 4.2b. Register `extensionHostStarter` in `src-tauri/src/ipc.rs` `vscode_hello` (`server.register("extensionHostStarter", ...)` with the app root; remove the `expect(dead_code)` line on it in `services/mod.rs`); give the extension host its MessagePort: Rust opens a `message_port::open` socket, passes its path as `VSCODE_TENACITY_PARENT_PORT` and bridges the renderer side (`vscode:createExtensionHostMessageChannel` / acquirePort in `preload/preload.js`). Then 4.6 gate.
- Noticed, not fixed: two app launches at the same instant can both claim the single-instance socket (needs a lock file, `src-tauri/src/launch.rs`); 3.12 storage broadcast (W52).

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
