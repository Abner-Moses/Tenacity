# HANDOFF: where the last agent stopped

Every agent (Claude or Codex) reads this first and rewrites the "Now" section before it stops,
even mid-item. Keep it short and factual. Older entries move to "Log" (newest first, one paragraph
each). The plan itself lives in `docs/ROADMAP.md`; don't duplicate it here.

## Now

- **Updated:** 2026-12-05 by Claude (Opus 5.5 lead; Sonnet developers, Opus 5.5 senior review, Haiku writers).
- **Branch / last green commit:** `claude/great-johnson-yfcc6q`, code at `efb7c302` plus this docs commit.
- **Current item:** ROADMAP 2.1-2.7 done; 2.8 waits for Level 4; **2.9 (the Level 2 gate) is next**.
- **What I did:**
  - `acaaaac0` 2.1 tracer: the Rust IPC server accepts the client's hello (context string) and `Initialize`
    frames (W31); `product.json` gets `builtInExtensionsEnabledWithAutoUpdates: []` (the extension scanner
    crashed without it; upstream Code-OSS has the same gap, W37).
  - 2.2 `0249f095` nativeHost `isGPUCompositingEnabled`, `syncSystemWideKeybindings`, `updateTouchBar`,
    `clearToasts` (W32).
  - 2.3 `ac7ccee2` `userDataProfiles` (W33); `717c6617` the default profile's `extensionsResource` is now
    `~/<dataFolderName>/extensions/extensions.json`, like upstream.
  - 2.4 `c339559e` `workspaces` recents, same storage key, scope and format as upstream (W35).
  - 2.5 `fac9b6c1` `keyboardLayout` via macOS TIS/`UCKeyTranslate`, no new crates (W34).
  - 2.6 `8319d09c` + `d7428ad4` (senior-review fixes) `menubar`: native menu; items with a shortcut send
    `runKeybinding`; About, Preferences and Window menus (W36).
  - `ff5c351a` docs: senior engineers on Opus 5.5; self-contained task briefs (owner's rules).
  - Subagent tokens: developers 62k, 82k, 85k, 112k, 89k + 101k (menubar incl. fixes); Opus senior review
    110k; Haiku writer 65k.
- **Gate results:** typecheck 0; layers OK; compile OK; test-node 10,593 passing, 14 failing (known
  "Extension Gallery Service"); cargo test 26 passed. Tracer: 0 `NotImplemented`; a screenshot shows the
  folder, the restored editor and the native menu bar.
- **Next task:** ROADMAP 2.9 (the brief is there). It needs a person, or Accessibility permission for the
  terminal (`osascript` keystrokes failed with error 1002). Then Level 3; 3.1 needs the owner's
  dialog-library choice.
- **Unreviewed `[codex]` commits:** none.
- **Open questions for the owner:** (1) is the inert `window.*LinkPresentation*` no-op fine, or should the
  markdown rich-link code go too? (2) remove `isMachineScoped` / `ExtensionInstallSource.SETTINGS_SYNC` now or
  later? (3) 3.1 dialogs: `tauri-plugin-dialog` or `rfd`?
- **Active work (claims, see `docs/BRANCHES.md`):** none.
- **Blocked:** 2.9 needs a person (see above).
- **Last safe tag:** `safe/2026-12-05-opus`. Recovery: `docs/RECOVERY.md`.
- **Noticed (not done):** the `keyboardLayout` unit test calls TIS off the main thread (it passes; mark it
  `#[ignore]` if it ever flakes); `vscode_hello` builds the whole window config just to get the default
  profile (cheap; `window_config.rs` could expose the profile alone); the renderer asks for
  `externalTerminal`, which no ROADMAP item covers yet. Still open from before: `policiesData` plumbing,
  the `remote` view container, the `FilePolicyService` test helper, agents stubs in `workbenchTestServices.ts`.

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
