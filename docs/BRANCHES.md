# BRANCHES: who works where (Claude vs Codex)

One rule set for every contributor and every agent. Two lines of work, never mixed.

## The branches

| Branch | Who pushes to it | What it holds |
|---|---|---|
| `claude/great-johnson-yfcc6q` | Claude users only | The main line. Claude's work, plus Codex work **after** review. |
| `codex/main` | Codex users only | Codex's integration branch. Reaches the main line only through a Claude Opus review merge. |
| `claude/<item>` (e.g. `claude/L2-tracer`) | the one Claude user who claimed it | One ROADMAP item in progress. |
| `codex/<item>` (e.g. `codex/C2-accounts`) | the one Codex user who claimed it | One CODEX-ROADMAP item in progress. |
| `wip/<item>` | anyone | Parked unfinished work (stash snapshots). |

Hard rules:
- **Codex never pushes to `claude/*`. Claude never pushes to `codex/*`.**
- **Task ownership:** Codex takes items only from `docs/CODEX-ROADMAP.md`; Claude takes `docs/ROADMAP.md`
  items **not** marked "→ Codex". The one shared part is CODEX-ROADMAP Part C: the first to claim it has all of it.
- Never force-push, never delete someone else's branch, never rebase pushed commits.

## Current base (2026-12-26, until the main line catches up)

The newest code is on `claude/6.2-python`; the main line and `codex/main` are far behind it. Until the owner
approves the merge into the main line, new item branches start there:
```bash
git fetch origin
git worktree add .claude/worktrees/codex-<item-id> -b codex/<item-id>-<slug> origin/claude/6.2-python   # Codex
git worktree add .claude/worktrees/<item-id> -b claude/<item-id>-<slug> origin/claude/6.2-python        # Claude
```
Claude's current worktree is named in `docs/HANDOFF.md` "Now". Codex pushes only its `codex/<item>` branch;
Claude Opus reviews it and merges it into `claude/6.2-python`. In this phase, skip "Keeping Codex current with
the main line" and don't merge items into `codex/main`. Delete this section after the main-line merge.

## Claiming an item (prevents two people working on the same thing)

A pushed item branch **is** the claim. Before starting:
```bash
git fetch origin --prune
git branch -r | grep -E "origin/(claude|codex)/<item-id>"   # e.g. C2 or L2
```
- If it prints anything, someone has it: take the next unticked item instead.
- If not, claim it at once:
  - Codex: `git switch -c codex/<item-id>-<slug> origin/codex/main && git push -u origin HEAD`
  - Claude: `git switch -c claude/<item-id>-<slug> origin/claude/great-johnson-yfcc6q && git push -u origin HEAD`
- Add the claim to `docs/HANDOFF.md` "Active work" (who, item, branch, date) in your first commit.
- A claim with no new commits for 3 days may be taken over: note it in HANDOFF, continue on that branch.

## Finishing an item

On your item branch: work, run the four gates, commit, push. Then merge into **your own** integration
branch, without fast-forward so the item stays one visible unit:
```bash
# Codex
git switch codex/main && git pull --ff-only && git merge --no-ff codex/<item-branch>
# run the gates again on the merged tree, then:
git push
# Claude: the same with claude/great-johnson-yfcc6q instead of codex/main
```
Tick the item, update HANDOFF (remove the "Active work" entry, log the result). Keep the item branch.

## Keeping Codex current with the main line

At the start of every Codex session, before claiming:
```bash
git fetch origin
git switch codex/main && git pull --ff-only
git merge --no-ff origin/claude/great-johnson-yfcc6q      # Claude's work and reviewed merges
# gates; push
```
Conflicts should be rare because the task lists are disjoint. If one happens in a file the Codex item
doesn't own, take the main line's version: `git checkout origin/claude/great-johnson-yfcc6q -- <file>`,
run the gates, note it in HANDOFF.

## Review merge: Codex work into the main line (Claude Opus or the maintainer only)

```bash
git fetch origin
git switch claude/great-johnson-yfcc6q && git pull --ff-only
git log --oneline claude/great-johnson-yfcc6q..origin/codex/main     # what is new from Codex
# review it: the `reviewer` checklist in AGENTS.md, and read every risky deletion
git merge --no-ff origin/codex/main -m "merge: reviewed Codex work"
# gates; push; then tag the reviewed state:
git tag -a safe/<date>-opus -m "reviewed Codex merge" && git push origin --tags
```
- All good up to some commit: merge only up to it, `git merge --no-ff <last-good-sha>`.
- Findings: don't merge the bad part. Write them in HANDOFF "Review findings for Codex"; a Codex user
  fixes them on `codex/main` (Claude never pushes there).

## Agent worktrees

Worktrees made with `isolation: "worktree"` start from the default branch `claude/great-johnson-yfcc6q`,
not from the lead's current branch. Merge the item branch into the main line and push before hiring
worktree agents. Agents use WIP commits, never the shared git stash.

## Recovery

`docs/RECOVERY.md` applies per branch. A bad Codex session is undone on `codex/main` by a Codex user
(revert); it never reaches the main line because the review merge stops it.
