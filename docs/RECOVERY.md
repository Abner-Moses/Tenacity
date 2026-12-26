# RECOVERY: undoing bad agent work (any scale)

Goal: no agent mistake, however large, costs more than re-running the work. Every reviewed good
state is tagged; every agent commit is labelled; nothing is ever force-pushed.

## Safeguards

| Rail | How |
|---|---|
| Safe tags | `safe/<date>-<who>` marks a state a strong reviewer (a Claude Opus session or the project maintainer) checked, all gates green. First: `safe/2026-12-02-opus` (`f1317079`). List: `git tag -l 'safe/*'`. Only a Claude Opus session or the maintainer creates `safe/` tags. |
| Session tags | Codex tags the branch **before** each session: `git tag codex/start/<YYYY-MM-DD-HHMM> && git push origin --tags`. |
| Labelled commits | Codex commits start with `[codex]`; the body names the model that wrote the change (`model: gpt-6.1-terra`). Find them: `git log --oneline --grep='^\[codex\]'`. |
| Gates per commit | A commit is only made after all four gates pass, so every commit is a usable restore point. |
| Never rewrite history | No `push --force`, no `reset --hard` on the shared branch, no rebase of pushed commits. Fixes are new commits or `git revert`. |
| WIP on branches | Unfinished work lives on `wip/<item>` branches, never on the main branch. |
| Branch protection (recommended) | On GitHub, protect `claude/great-johnson-yfcc6q`: block force-pushes and deletion (Settings → Branches). |

## Level 1: one bad commit

```bash
git revert <sha>                     # a new commit that undoes it
# run the four gates (AGENTS.md)
git push
```
Untick the CODEX-ROADMAP / ROADMAP item it belonged to and note it in HANDOFF.md.

## Level 2: a run of bad commits (one session went wrong)

```bash
git log --oneline codex/start/<tag>..HEAD             # what the session did
git revert --no-edit <oldest-bad>^..<newest-bad>      # undo the range as new commits
# gates, push, untick the items, note in HANDOFF.md
```
If only some commits in the range are bad, revert just those: `git revert <sha1> <sha2> ...`.

## Level 3: "generational" mess (many sessions, unclear what's good)

Don't untangle it on the shared branch. Rebuild next to it:
```bash
git fetch origin --tags
git switch -c recovery/<date> safe/<latest-good-tag>     # start from the last reviewed state
git log --oneline --reverse safe/<latest-good-tag>..origin/claude/great-johnson-yfcc6q   # candidates
git cherry-pick <sha>          # one at a time, oldest first; run the gates after each
                               # skip any commit that fails the gates or that review rejects
git push origin recovery/<date>
```
Then a Claude Opus session or the maintainer compares `recovery/<date>` with the shared branch and decides
whether `recovery/<date>` becomes the work branch (then update the branch name in CLAUDE.md, AGENTS.md
and HANDOFF.md in one commit). The old branch stays as history; never delete it.

## Finding which commit broke things

```bash
git bisect start HEAD safe/<latest-good-tag>
git bisect run sh -c 'pnpm run typecheck-client 2>&1 | grep -q "error TS" && exit 1 || exit 0'
git bisect reset
```
For a runtime break (for example the app shows an empty window), use the step 5 tracer commands in
CLAUDE.md as the test instead of typecheck.

## After any recovery

1. HANDOFF.md "Log": what went wrong, which commits, which level you used.
2. If a rule would have prevented it, add that rule to AGENTS.md (Codex) or CLAUDE.md (Claude).
   Add rules only for mistakes that actually happened.
3. Ask a Claude Opus session or the maintainer for a new `safe/` tag once the result is reviewed.
