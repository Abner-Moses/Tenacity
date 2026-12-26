# CODEX-ROADMAP: the exact tasks Codex owns

Codex works **only** on the items here, top to bottom. Claude works on `docs/ROADMAP.md` items not
marked "→ Codex". That split keeps the two agents out of each other's files. Each item is sized like
a Sonnet-class task: one clear change, an exact file list, a hard "Done when". Before starting,
read `AGENTS.md` (protocol, gates, checklist) and CLAUDE.md "Strip conventions".

Per item: claim it on its own branch `codex/<item-id>-<slug>` from `codex/main` (`docs/BRANCHES.md`),
tag the start (`docs/RECOVERY.md`), do it, run the four gates, answer the checklist in
`docs/HANDOFF.md`, commit `[codex] <prefix>: <what>`, push, tick the box here AND the matching
ROADMAP box, then the next item. If blocked: follow the loop breaker in AGENTS.md and move on.

Suggested model per item (see AGENTS.md "Model routing"): **driver** = the model the main session
runs; **delegate** = a subagent from `.codex/agents/`. Split each item over several small subagents
(one sub-task each) so no single context grows large (AGENTS.md "Model routing").

## Part A: finish the strip (ROADMAP 1.4–1.5)

**Part A is done (by Claude, 2026-12-05).** Part B is done too. **Codex's open items are in Part C.**

- [x] (done by Claude, 2026-12-05, 9b1cab4b) **C1 = ROADMAP 1.4a Telemetry and experiments.** Driver: gpt-6.2-sol. Delegate the ~10
  mechanical typecheck fixes to `strip-fixer` (gpt-6.1-terra), one file group per subagent.
  Start: `git fetch origin wip/telemetry-strip && git stash apply FETCH_HEAD`.
  Exact per-file fixes: ROADMAP 1.4a. Keep `ITelemetryService` + `NullTelemetryService`.
  Done when: four gates green; `grep -rn "1dsAppender\|customEndpointTelemetryService" src` empty.
- [x] (done by Claude, 2026-12-05, 0c55ab98) **C2 = ROADMAP 1.4b Accounts.** Driver: gpt-6.2-sol. First run `scout` (gpt-6.1-sol, read-only):
  "list every file importing `platform/defaultAccount/` or using `IDefaultAccountService`, and for
  each, the lines that read the account and what kept feature (if any) they affect". Then delete per
  that list. Keep `workbench/services/authentication`.
  Done when: gates green; `grep -rln "IDefaultAccountService\|platform/defaultAccount/" src` empty.
- [x] (done by Claude, 2026-12-05, fce79080) **C3 = ROADMAP 1.4c Policy.** Driver: gpt-6.2-sol, delegate deletions to `strip-fixer`.
  Exact file list: ROADMAP 1.4c. Keep `platform/policy/common/policy.ts`.
  Done when: gates green; `ls src/vs/platform/policy/node` fails; `@vscode/policy-watcher` absent
  from `package.json`; `pnpm install` exits 0.
- [x] (done by Claude, 2026-12-05, 90254167, c8ee972c) **C4 = ROADMAP 1.4d 1DS dependencies.** Delegate entirely to `strip-fixer`.
  Done when: `grep -rn "@microsoft/1ds" src package.json` empty; `pnpm install` exits 0; gates green.
- [x] (done by Claude, 2026-12-05, 0f69af51, e906c0f2) **C5 = ROADMAP 1.5a Update UI.** Driver: gpt-6.2-sol. Exact steps: ROADMAP 1.5a (switch
  `workbench.desktop.main.ts:41` to the browser update service, delete the listed files). Add the
  WORKAROUNDS.md row. Done when: gates green; `src/vs/workbench/services/update/electron-browser` gone.
- [x] (done by Claude, 2026-12-05, 3e63c6aa) **C6 = ROADMAP 1.5b Remote UI.** Driver: gpt-6.2-sol after a `scout` pass on
  `workbench/contrib/remote`. Keep `IRemoteAgentService` returning "no remote".
  Done when: gates green; what was kept is listed in HANDOFF with the reason.
- [x] (not needed: Part A was done by Claude and reviewed by the lead, 2026-12-05) **C7 Review checkpoint.** Run `reviewer` (gpt-6.1-sol, high effort) over
  `git log codex/start/<first tag of Part A>..HEAD`: "for each commit, list behaviour of KEPT features
  that the diff removed or changed". Fix real findings in new commits. Done when: findings are fixed
  or written in HANDOFF "Open questions". Then ask Claude or the project lead for a `safe/` tag.

## Part B: contained Rust channel ports (ROADMAP Level 3 items Claude doesn't need first)

Pattern for every port: `src-tauri/src/services/README.md`. Read the upstream TS **client** and the
upstream **main-process implementation** before writing Rust. Same channel name, command names,
argument and return shapes, error names. One unit test per non-trivial function. Gates: the four +
`cargo test --workspace`. Commit `[codex] main: port <channel> channel`.

- [x] (done by Claude, 2026-12-17, W69) **C8 `encryption` channel (= ROADMAP 3.6).** Upstream: client
  `src/vs/workbench/services/encryption/electron-browser/encryptionService.ts` (registers
  `'encryption'` as a main-process remote service), interface `src/vs/platform/encryption/common/encryptionService.ts`,
  implementation `src/vs/platform/encryption/electron-main/encryptionMainService.ts`, registration
  `src/vs/code/electron-main/app.ts` (~line 1299). Rust: `src-tauri/src/services/encryption.rs`
  using the macOS Keychain via the `keyring` crate (confirm the dependency with the project lead first:
  write it in HANDOFF "Open questions" and skip to C9 if no answer is recorded in DECISIONS.md).
  Done when: `encrypt` then `decrypt` round-trips in a unit test; `isEncryptionAvailable` returns true
  on macOS; registered in `src-tauri/src/ipc.rs` → `vscode_hello`.
- [x] (done by Claude, 2026-12-05, ROADMAP 2.5) **C9 `keyboardLayout` channel (part of ROADMAP Level 2).** Upstream: interface and client
  `src/vs/platform/keyboardLayout/common/keyboardLayout.ts` / `keyboardLayoutService.ts`,
  implementation `src/vs/platform/keyboardLayout/electron-main/keyboardLayoutMainService.ts`,
  registration `app.ts` (~line 1307). Upstream uses the `native-keymap` addon; the Rust version may
  return the US layout data first: `// shortcut: fixed US layout, read the real layout via
  TISCopyCurrentKeyboardLayoutInputSource when non-US users report wrong shortcuts` + a WORKAROUNDS row.
  Done when: `getKeyboardLayoutData` returns `{ keyboardLayoutInfo, keyboardMapping }` in upstream's
  shape (unit test on the shape); `onDidChangeKeyboardLayout` is a valid event that never fires.

## Part C: the checks on the running app (done 2026-12-26)

Shared with Claude: whoever continues first claims the whole part (`codex/C10-gui-checks`, or Claude's
branch in HANDOFF "Now"), and the other agent takes nothing from it. Base branch: `docs/BRANCHES.md`
"Current base". The evidence so far and the suspected causes are in HANDOFF "Now", "Next task"; read that
first. Driver: gpt-6.2-sol; `scout` before each fix, `reviewer` after it.

- [x] (done by Claude, 2026-12-26: not a bug, see HAND-CHECKS A1.4) **C10 Cancel in 3-button dialogs** (HANDOFF next task 1). Files: `src-tauri/src/services/native_host.rs`
  (`show_message_box`, `message_buttons`, `answer_index`). Needs screen control to reproduce.
  Done when: Cancel and Escape in the save prompt leave the file unsaved and the tab open, or the bug is shown
  not to exist (the steps are written in HANDOFF); gates green.
- [x] (done by Claude, 2026-12-26, W78) **C11 Blank webviews** (HANDOFF next task 2). File:
  `src/vs/workbench/contrib/webview/browser/pre/index.html` (`workerReady`, about line 265-305). Changing its
  inline script means updating the script hash in that file's CSP, if it has one. Don't widen the CSP or the
  navigation guard. Done when: HAND-CHECKS A4.1 and A4.2 pass in the built app; gates green.
- [x] (done by Claude, 2026-12-26) **C12 The `NOT RUN` and `PARTLY` lines in `docs/HAND-CHECKS.md`.** Needs screen control. Write the result
  on each line; each FAIL becomes a fix. Done when: only `OWNER` lines are left without a PASS.

## Adding items

Only Claude (Opus) or the project lead adds items here, after the matching ROADMAP item has exact files and a
"Done when". Codex may propose items in HANDOFF "Noticed", not add them.
