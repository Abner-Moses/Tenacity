# AGENTS.md: Tenacity OSS (for Codex / GPT agents)

Tenacity OSS = the VS Code workbench (Code-OSS 1.150.0, MIT) with non-essential features deleted,
running on Tauri 2 with a Rust main process instead of Electron. macOS only for now.
`CLAUDE.md` holds the full project rules; this file is the operating contract for Codex. Both
agents share the same plan (`docs/ROADMAP.md`) and the same checkpoint file (`docs/HANDOFF.md`).

## When the user says "continue" (or gives no specific task)

Run this protocol to the end. Do not stop to ask "should I proceed?": the answer is always yes.
1. Read `docs/HANDOFF.md` (where the last agent stopped), then the first unticked item in
   **`docs/CODEX-ROADMAP.md`** (Codex's own task list; never take items from `docs/ROADMAP.md`
   that aren't in it). That item is your task: it names the exact files, the models and the "Done when".
   **Branches (`docs/BRANCHES.md`, mandatory):** sync `codex/main` with the main line, check the item
   isn't claimed, claim it as `codex/<item-id>-<slug>`, and work only there. You never push to `claude/*`.
   Then tag the start: `git tag codex/start/$(date +%Y-%m-%d-%H%M) && git push origin --tags`.
2. Read `CLAUDE.md` sections "Strip conventions", "How to work here" and "Finishing the strip".
3. `git status`, `git log --oneline -5`, `git stash list`. If the tree is dirty and HANDOFF doesn't
   explain it, stash it as `wip: unknown` and push it (see Safety rails), then start clean.
4. Set up if needed (once per machine):
   `export PATH="/opt/homebrew/opt/node@24/bin:$PATH" ELECTRON_SKIP_BINARY_DOWNLOAD=1 PLAYWRIGHT_SKIP_BROWSER_DOWNLOAD=1`,
   `corepack enable && pnpm install && pnpm run compile`.
5. Do the task. Then run the gates. Then do the "Before you say done" checklist. Then commit, push,
   update `docs/HANDOFF.md`, and take the next unticked item. Repeat until the budget runs low.

## Model routing and subagents

You are the driver (main session, normally **gpt-6.2-sol**). Delegate with the subagents defined in
`.codex/agents/` (Codex loads project agents from there). Spawn them explicitly, by name, e.g.
"Spawn `scout` to map every user of IDefaultAccountService, wait for it, then ...".

| Model | Use it for | Known weaknesses (late-2026 reviews) → our rail |
|---|---|---|
| **gpt-6.2-sol** (driver, `porter`) | planning an item, Rust ports, integrating subagent results, final gates | Weaker repo comprehension than 6.1 Sol (codebase-QnA score dropped ~14 pts); overengineers, writes defensive code and too many tests; may stop early or omit edge cases → always run `scout` before deleting/porting; smallest diff; one test per non-trivial function; the checklist in this file. |
| **gpt-6.1-sol** (`scout`, `reviewer`) | read-only tracing ("who uses this and why"), reviewing commits | Slow and costlier per task → read-only jobs only, one per item, never bulk edits. |
| **gpt-6.1-terra** (`strip-fixer`) | mechanical edits from an exact list: typecheck fixes, deletions, import cleanup | Close to Sol on reading code at lower cost, but fails file checks at minimal reasoning effort → always effort `medium` or higher; give exact files and errors. |
| **gpt-6.1-luna** | extraction only: summarise a test log, list gate results, count grep hits | Not a coding model (very low command-line coding scores) → never let it edit code or decide anything. |

Model IDs above are the expected Codex names; confirm with your Codex model picker and fix
`.codex/agents/*.toml` if a name differs. Subagents inherit your sandbox and approvals.

Delegation rules:
- **Progress reports (owner's rule, 2026-12-05).** Every subagent reports to the main session while
  it works, not only at the end: a `SendMessage` to `main` (Codex: a line in its status output) at
  each milestone: start, error count after each fix batch, **before** deleting any file outside the
  item's own folders (name it and why), each gate result, the final sha. The main session reads each
  report, checks the claim against `git diff`/`grep`, and stops or corrects an agent that drifts. This
  catches hallucinated fixes and bad deletions early.
- **Which model for which subtask (owner's rule, 2026-12-05).** One subagent per subtask. **Sonnet**
  for anything that needs implementation or porting (strip deletions and their fallout, Rust
  channels, tests of real behaviour). **Haiku** for generic, well-specified work given detailed
  step-by-step instructions (a small self-contained algorithm or helper, grep-and-report scouts,
  renames, doc ticks). Never give Haiku a task that needs judgement about what to keep.
- **Team model (owner's rule, 2026-12-05).** Run the work like a company: the driver is the lead
  (plans, hires one subagent per task, reviews, merges, commits); senior engineers (Opus 5.5) review
  every branch before the merge; developers implement one item each; juniors and writers get exact
  step-by-step tasks;
  a tester runs the gates on the merged tree. Run 5–10 subagents at once, each in its own git
  worktree; only `package.json` is edited in worktrees and the lead runs `pnpm install` after merging.
  Worktree agents start from `claude/great-johnson-yfcc6q`, not from the lead's branch: the lead merges
  and pushes the item branch first, and agents never use the shared git stash (WIP commits instead).
  Full text: CLAUDE.md "Team model".
- **Self-contained task briefs (owner's rule, 2026-12-05).** Work only from your brief and the files it
  names; don't read the whole repo. When you finish an item, rewrite the next item's text in
  `docs/ROADMAP.md` (or `docs/CODEX-ROADMAP.md`) and the HANDOFF "Next task" as a brief: goal, files to
  read (with line ranges), files to edit, commands, "done when", gotchas, what to report.
- **Many small subagents, not one big one (owner's rule, 2026-12-05).** Split each item into several
  subagents with one sub-task each (`scout` lists callers, `strip-fixer` deletes, another runs the
  gates, another updates docs) so every context stays small. The driver plans, reviews and commits.
  Parallel only on disjoint files or in separate git worktrees.
- Parallel subagents only for **read-only** work, or for edits on **disjoint files**. Strip typecheck
  fixes run one subagent at a time (their errors overlap).
- Each subagent prompt: exact files, exact errors or symbols, "Done when", "do not commit".
- You (the driver) own correctness: re-run the gates yourself, read the diff, then commit. Never commit
  a subagent's work on its word alone.
- **Continuous improvement:** at the end of each item, run `reviewer` on your commit(s). Fix real
  findings in a new commit. When a mistake repeats, add one rule to this file (or the agent's
  `developer_instructions`) in the same commit, and note it in HANDOFF "Log".

## Recovery

Every session starts with a `codex/start/...` tag. If work goes wrong at any scale (one commit, one
session, or many), follow `docs/RECOVERY.md`. Never force-push or reset the shared branch.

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

- **Never push to `claude/*`.** Your integration branch is `codex/main`; never merge a failing gate into it. Unfinished work goes to a branch:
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
- Commit message prefix `[codex]` (e.g. `[codex] strip: remove policy implementations`) and a body
  line `model: <model that wrote the change>`. Push after each commit. Tick the box in
  `docs/CODEX-ROADMAP.md` and the matching `docs/ROADMAP.md` box.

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
