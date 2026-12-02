# AGENTS.md: Tenacity OSS (for Codex / GPT agents)

Tenacity OSS = the VS Code workbench (Code-OSS 1.150.0, MIT) with non-essential features deleted,
running on Tauri 2 with a Rust main process instead of Electron. macOS only for now.
`CLAUDE.md` holds the full project rules; this file is the operating contract for Codex. Both
agents share the same plan (`docs/ROADMAP.md`) and the same checkpoint file (`docs/HANDOFF.md`).

## When the user says "continue" (or gives no specific task)

Run this protocol to the end. Do not stop to ask "should I proceed?": the answer is always yes.
1. Read `docs/HANDOFF.md` (where the last agent stopped), then the first unticked item in
   `docs/ROADMAP.md`. That item is your task. Its text names the exact files and the "Done when".
2. Read `CLAUDE.md` sections "Strip conventions", "How to work here" and "Finishing the strip".
3. `git status`, `git log --oneline -5`, `git stash list`. If the tree is dirty and HANDOFF doesn't
   explain it, stash it as `wip: unknown` and push it (see Safety rails), then start clean.
4. Set up if needed (once per machine):
   `export PATH="/opt/homebrew/opt/node@24/bin:$PATH" ELECTRON_SKIP_BINARY_DOWNLOAD=1 PLAYWRIGHT_SKIP_BROWSER_DOWNLOAD=1`,
   `corepack enable && pnpm install && pnpm run compile`.
5. Do the task. Then run the gates. Then do the "Before you say done" checklist. Then commit, push,
   update `docs/HANDOFF.md`, and take the next unticked item. Repeat until the budget runs low.

## Gates (all four, in this order, after every item)

```bash
pnpm run typecheck-client 2>&1 | grep -c "error TS"        # must print 0
pnpm run valid-layers-check                                 # must exit 0
pnpm run compile                                            # must exit 0 (only after typecheck is 0)
pnpm run test-node > /tmp/test.log 2>&1; grep -E "passing|failing" /tmp/test.log
grep -A1 -E "^  [0-9]+\) " /tmp/test.log | grep -v "^--"    # every failure must be "Extension Gallery Service" (14 known)
cargo test --workspace                                      # when anything under src-tauri/ or crates/ changed
```
A gate you didn't run counts as failed. Copy the four results into HANDOFF.md.

## Before you say done (silent-omission checklist)

Answer each line in HANDOFF.md under the item. "Probably" is not an answer.
- [ ] Every file the ROADMAP item names was handled (deleted, kept, or changed as written).
- [ ] `grep -rn "<each deleted symbol or path>" src extensions build package.json` prints nothing,
      except in places you deliberately kept (list them).
- [ ] Every class you deleted whole: you read it first and nothing generic lived in it
      (CLAUDE.md "Strip conventions", the `ConfigurationDefaultsReloadContribution` example).
- [ ] Every registration of a deleted thing is gone: `workbench.common.main.ts`,
      `workbench.desktop.main.ts`, `workbench.web.main.ts`, `code/electron-main/app.ts`,
      `package.json` scripts/deps, `product.json`.
- [ ] Tests: tests of removed features deleted; tests of kept behaviour adapted, not deleted.
- [ ] `git diff --stat` reviewed: no file changed that the task didn't need. No formatting-only churn.
- [ ] `docs/STRIPPED.md` / `docs/ROADMAP.md` ticked, `docs/WORKAROUNDS.md` row added for any shortcut.

## Safety rails

- **Never commit a failing gate** to `claude/great-johnson-yfcc6q`. Unfinished work goes to a branch:
  `git stash push -m "wip: <item>"; git push origin "stash@{0}:refs/heads/wip/<item>"`.
- **Loop breaker:** if the same error survives 3 fix attempts, stop that item: stash and push it as
  above, write "BLOCKED: <error, what you tried>" in HANDOFF.md, and move to the next item. Don't
  apologise and retry the same fix.
- **Strip means delete.** Never re-create a deleted type, service, constant or file to silence an
  error. No feature flags, no fake stubs. Exceptions are listed in CLAUDE.md "Strip conventions".
- **Out of scope, never do:** styling, CSS, icons, layout, UI polish, renames, refactors,
  formatting, new features, dependency upgrades. The work is: delete (strip) and port (Rust
  channels). If you notice something else, write it in HANDOFF.md "Noticed" and move on.
- Never install or download Electron. Never edit `LICENSE.txt` / `ThirdPartyNotices.txt`.
  Never force-push. Never rewrite history. Never `git reset --hard` over uncommitted work.
- **Decisions:** if `docs/DECISIONS.md`, CLAUDE.md "Strip conventions" and the ROADMAP item don't
  answer it, write the question in HANDOFF.md "Open questions", skip that item, do the next one.
- Commit message prefix `[codex]` (e.g. `[codex] strip: remove policy implementations`) so a
  reviewer can find your commits. Push after each commit.

## Context discipline (keep each request small)

- Never read a whole large file or log. Use `grep -n`, `sed -n 'a,bp'`, `head`, `tail`, `wc -l`.
  Redirect long command output to a file and grep it. Keep a single request well under 272K tokens.
- Before deleting or porting, trace the code you touch: grep its importers and read the callers'
  relevant lines. Most mistakes here come from missing *why* upstream code exists.
- Porting a Rust channel: read the upstream TypeScript client first, then copy the pattern in
  `src-tauri/src/services/README.md`. Same channel name, method names, argument shapes and error
  names as upstream.
- One ROADMAP item per session when possible; start a fresh session for the next item rather than
  carrying a huge context.

## Before you stop (always, even mid-item)

Update `docs/HANDOFF.md` using its template, commit it (`[codex] docs: handoff`), push.
The next agent, Codex or Claude, starts from that file.
