# AGENTS.md: Tenacity (for Codex / GPT agents)

Tenacity = the VS Code workbench (Code-OSS 1.150.0, MIT) with non-essential features deleted,
running on Tauri 2 with a Rust main process instead of Electron. macOS only for now.
`CLAUDE.md` holds the full project rules; this file is the operating contract for Codex. Both
agents share the same plan (`docs/ROADMAP.md`) and the same checkpoint file (`docs/HANDOFF.md`).

## Resuming work ("continue", or no specific task)

Run this protocol to the end. Do not stop to ask whether to proceed.
1. Read `docs/HANDOFF.md` (where the last agent stopped), then the first unticked item in
   **`docs/CODEX-ROADMAP.md`** (Codex's own task list; never take items from `docs/ROADMAP.md`
   that aren't in it). That item is your task: it names the exact files, the models and the "Done when".
   **Base branch until the main line catches up:** the newest code is on `claude/6.2-python`, not on the
   main line. Start from it as `docs/BRANCHES.md` "Current base" shows.
   **Branches (`docs/BRANCHES.md`, mandatory):** check the item
   isn't claimed, claim it as `codex/<item-id>-<slug>`, and work only there. Codex never pushes to `claude/*`.
   Then tag the start: `git tag codex/start/$(date +%Y-%m-%d-%H%M) && git push origin --tags`.
2. Read `CLAUDE.md` sections "Strip conventions", "How to work here" and "Finishing the strip".
3. `git status`, `git log --oneline -5`, `git stash list`. If the tree is dirty and HANDOFF doesn't
   explain it, stash it as `wip: unknown` and push it (see Safety rails), then start clean.
   Status in short: all planned code is written and Electron is out of the tree. The checks on the running
   app (`docs/HAND-CHECKS.md`) are done except its `OWNER` lines; the merge into the main line waits for the owner.
4. Set up if needed (once per machine):
   `export PATH="/opt/homebrew/opt/node@24/bin:$PATH" ELECTRON_SKIP_BINARY_DOWNLOAD=1 PLAYWRIGHT_SKIP_BROWSER_DOWNLOAD=1`,
   `corepack enable && pnpm install && pnpm run compile`.
5. Work rules that replace Claude's skills (use the skill of the same name if your setup has it):
   - Every change (`ponytail`): the smallest complete change; delete before you add; one test for new logic.
   - A bug (`systematic-debugging`): reproduce it, find the cause with evidence, fix the cause once, then
     repeat the failing step. No guessed fixes.
   - A check on the running app (`computer-use`): needs screen control. Without it, do the code tasks and
     leave the check's result line as it is; never write PASS for something you didn't see.
   - IPC, URL, process or file changes (`security-review`): validate the input and fail closed.
   - Before "done" (`verification-before-completion`): run the gates and copy the results.
6. Do the task. Then run the gates. Then do the "Before you say done" checklist. Then commit, push,
   update `docs/HANDOFF.md`, and take the next unticked item. Repeat until the session ends.

## Model routing and subagents

The driver is the main session (normally **gpt-6.2-sol**). It delegates with the subagents defined in
`.codex/agents/` (Codex loads project agents from there), spawned explicitly by name, e.g.
"Spawn `scout` to map every user of IDefaultAccountService, wait for it, then ...".

| Model | Use it for | Known weaknesses (late-2026 reviews) and the rail against them |
|---|---|---|
| **gpt-6.2-sol** (driver, `porter`) | planning an item, Rust ports, integrating subagent results, final gates | Weaker repo comprehension than 6.1 Sol (codebase-QnA score dropped ~14 pts); overengineers, writes defensive code and too many tests; may stop early or omit edge cases. Rail: run `scout` before deleting or porting; smallest diff; one test per non-trivial function; the checklist in this file. |
| **gpt-6.1-sol** (`scout`, `reviewer`) | read-only tracing ("who uses this and why"), reviewing commits | Slow and costlier per task. Rail: read-only jobs only, one per item, never bulk edits. |
| **gpt-6.1-terra** (`strip-fixer`) | mechanical edits from an exact list: typecheck fixes, deletions, import cleanup | Close to Sol on reading code at lower cost, but fails file checks at minimal reasoning effort. Rail: effort `medium` or higher; give exact files and errors. |
| **gpt-6.1-luna** | extraction only: summarise a test log, list gate results, count grep hits | Not a coding model (very low command-line coding scores). Rail: never let it edit code or decide anything. |

Model IDs above are the expected Codex names; confirm them in the Codex model picker and fix
`.codex/agents/*.toml` if a name differs. Subagents inherit the driver's sandbox and approvals.

Delegation rules:
- **Progress reports.** Every subagent reports to the main session while it works, not only at the
  end: a `SendMessage` to `main` (Codex: a line in its status output) at each milestone: start,
  error count after each fix batch, **before** deleting any file outside the item's own folders
  (name it and why), each gate result, the final sha. The main session reads each report, checks the
  claim against `git diff`/`grep`, and stops or corrects an agent that drifts. This catches
  hallucinated fixes and bad deletions early.
- **One subagent per subtask, matched to the work.** Implementation and porting (strip deletions and
  their fallout, Rust channels, tests of real behaviour) go to a developer-class model. Generic,
  well-specified work with step-by-step instructions (a small self-contained helper, grep-and-report
  scouts, renames, doc ticks) goes to a junior-class model. A task that needs judgement about what
  to keep never goes to a junior.
- **Team workflow.** The driver is the lead: it plans, assigns one subagent per task, reviews, merges
  and commits. Senior engineers review every branch before the merge; developers implement one item
  each; juniors and writers get exact step-by-step tasks; a tester runs the gates on the merged tree.
  Up to 5-10 subagents run at once, each in its own git worktree. Only `package.json` is edited in
  worktrees, and the lead runs `pnpm install` after merging. Worktree agents start from
  `claude/great-johnson-yfcc6q`, not from the lead's branch: the lead merges and pushes the item
  branch first, and agents never use the shared git stash (WIP commits instead). Full text:
  CLAUDE.md "Team workflow".
- **Self-contained task briefs.** Work only from your brief and the files it names; don't read the
  whole repo. When you finish an item, rewrite the next item's text in `docs/ROADMAP.md` (or
  `docs/CODEX-ROADMAP.md`) and the HANDOFF "Next task" as a brief: goal, files to read (with line
  ranges), files to edit, commands, "done when", gotchas, what to report.
- **Many small subagents, not one big one.** Split each item into several subagents with one sub-task
  each (`scout` lists callers, `strip-fixer` deletes, another runs the gates, another updates docs)
  so every context stays small. The driver plans, reviews and commits. Parallel only on disjoint
  files or in separate git worktrees.
- Parallel subagents only for **read-only** work, or for edits on **disjoint files**. Strip typecheck
  fixes run one subagent at a time (their errors overlap).
- Each subagent prompt: exact files, exact errors or symbols, "Done when", "do not commit".
- The driver owns correctness: re-run the gates, read the diff, then commit. Never commit a
  subagent's work on its word alone.
- **Continuous improvement:** at the end of each item, run `reviewer` on the commit(s). Fix real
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
pnpm run test-node > /tmp/test.log 2>&1; grep -E "passing|failing" /tmp/test.log   # must show 0 failing
cargo test --workspace                                      # when anything under src-tauri/ or crates/ changed
```
A gate that wasn't run counts as failed. Copy the four results into HANDOFF.md.

## Before you say done (silent-omission checklist)

Answer each line in HANDOFF.md under the item. "Probably" is not an answer.
- [ ] Every file the ROADMAP item names was handled (deleted, kept, or changed as written).
- [ ] `grep -rn "<each deleted symbol or path>" src extensions build package.json` prints nothing,
      except in places deliberately kept (list them).
- [ ] Every class deleted whole was read first and nothing generic lived in it
      (CLAUDE.md "Strip conventions", the `ConfigurationDefaultsReloadContribution` example).
- [ ] Every registration of a deleted thing is gone: `workbench.common.main.ts`,
      `workbench.desktop.main.ts`, `workbench.web.main.ts`,
      `package.json` scripts/deps, `product.json`.
- [ ] Tests: tests of removed features deleted; tests of kept behaviour adapted, not deleted.
- [ ] `git diff --stat` reviewed: no file changed that the task didn't need. No formatting-only churn.
- [ ] `docs/STRIPPED.md` / `docs/ROADMAP.md` ticked, `docs/WORKAROUNDS.md` row added for any shortcut.

## Safety rails

- **Never push to `claude/*`.** The Codex integration branch is `codex/main`; never merge a failing
  gate into it. Unfinished work goes to a branch:
  `git stash push -m "wip: <item>"; git push origin "stash@{0}:refs/heads/wip/<item>"`.
- **Loop breaker:** if the same error survives 3 fix attempts, stop that item: stash and push it as
  above, write "BLOCKED: <error, what was tried>" in HANDOFF.md, and move to the next item. Don't
  retry the same fix.
- **Strip means delete.** Never re-create a deleted type, service, constant or file to silence an
  error. No feature flags, no fake stubs. Exceptions are listed in CLAUDE.md "Strip conventions".
- **Out of scope:** styling, CSS, icons, layout, UI polish, renames, refactors, formatting, new
  features, dependency upgrades. The work is: delete (strip), port (Rust channels) and fix what a check in
  `docs/HAND-CHECKS.md` shows broken. Anything else
  noticed goes in HANDOFF.md "Noticed".
- Never install or download Electron. Never edit `LICENSE.txt` / `ThirdPartyNotices.txt`.
  Never force-push. Never rewrite history. Never `git reset --hard` over uncommitted work.
- **Decisions:** if `docs/DECISIONS.md`, CLAUDE.md "Strip conventions" and the ROADMAP item don't
  answer a question, write it in HANDOFF.md "Open questions", skip that item, do the next one.
- Commit message prefix `[codex]` (e.g. `[codex] strip: remove policy implementations`) and a body
  line `model: <model that wrote the change>`. Push after each commit. Tick the box in
  `docs/CODEX-ROADMAP.md` and the matching `docs/ROADMAP.md` box.

## Context discipline (keep each request small)

- Never read a whole large file or log. Use `grep -n`, `sed -n 'a,bp'`, `head`, `tail`, `wc -l`.
  Redirect long command output to a file and grep it. Keep each request small.
- Before deleting or porting, trace the code: grep its importers and read the callers' relevant
  lines. Most mistakes here come from missing *why* upstream code exists.
- Porting a Rust channel: read the upstream TypeScript client first, then copy the pattern in
  `src-tauri/src/services/README.md`. Same channel name, method names, argument shapes and error
  names as upstream.
- One ROADMAP item per session when possible; start a fresh session for the next item rather than
  carrying a huge context.

## Before stopping (always, even mid-item)

Update `docs/HANDOFF.md` using its template, commit it (`[codex] docs: handoff`), push.
The next agent, Codex or Claude, starts from that file.
