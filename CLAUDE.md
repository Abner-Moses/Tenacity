# CLAUDE.md: Tenacity OSS

**Tenacity OSS** (by Continuum) is a barebones, essential IDE. It is the VS Code workbench
(from Code-OSS, MIT) with everything non-essential stripped out, running on **Tauri 2** instead
of Electron, with a **Rust main process**. Target: **macOS only for now** (owner's instruction,
2026-12-01). Windows comes later; Linux is out of scope. Mark macOS-only code with a
`// shortcut: macOS only, …` comment so it's easy to find when Windows starts.

## If the user just types "continue"

That means: pick up the next unfinished task without asking. Do this, in order:
1. Read `docs/HANDOFF.md` (where the last agent, Claude or Codex, stopped), then the "Current
   state" section below, then `docs/ROADMAP.md`.
   **Review unreviewed `[codex]` commits first** (listed in HANDOFF): `git show --stat <sha>`, then
   read the risky deletions; fix omissions in a follow-up commit and clear them from the list.
2. Check the tree: `git status`, `git log --oneline -5`, `git stash list`. A stash named
   `wip: <item>` is an unfinished strip item: pop it and finish it, or drop it and redo the item.
3. Do the setup in "Setup on a new Mac" if `node_modules/` or `out/` is missing.
4. Run the four gates (typecheck, layers, compile, test-node; see "Finishing the strip") to confirm
   the tree is green before you change anything.
5. Take the **first unticked item** in `docs/ROADMAP.md` (lowest level first). Do it, run the gates,
   update the docs (rule below), commit, push. Then the next item.
6. Stop and ask the user only for a decision not covered by `docs/DECISIONS.md`.
7. Before you stop (always, even mid-item): rewrite the "Now" section of `docs/HANDOFF.md`, commit, push.

Codex/GPT agents work from `AGENTS.md` and their own task list `docs/CODEX-ROADMAP.md` (ROADMAP
items 1.4a–1.5b and 3.6 belong to Codex: don't take them unless HANDOFF says Codex is not active).
Branches: Claude pushes only to `claude/*`, Codex only to `codex/*`; claim an item by pushing
`claude/<item-id>-<slug>` first, and merge `codex/main` into the main line only after review
(`docs/BRANCHES.md`, mandatory). Bad agent work at any scale: `docs/RECOVERY.md`. Only Claude Opus or the owner creates `safe/` tags. Their
commits are prefixed `[codex]`. Use Codex (GPT-6.2 Sol) for well-scoped ROADMAP items with exact
file lists and hard gates (most strip items, single-channel ports); keep Opus for cross-file
debugging, the step 5/7 tracer work and reviewing `[codex]` commits.

## Token management (owner's rules)

The owner works on a weekly usage limit. Real numbers from 2026-12-02: one focused subagent
fixing ~15–25 typecheck errors used 66–94k tokens; the whole remaining project is estimated at
11–28M tokens (most likely ~20M). Steps 5 and 7 carry the most risk.

**Model mix**
- **Haiku:** mechanical work with an exact list: unused imports/variables, ticking docs, renames,
  grep-and-report. Give it the exact files and errors.
- **Sonnet:** most real work: deleting a strip item and its fallout, porting one Rust channel,
  writing tests. One item per agent.
- **Opus (the main session):** plans, splits work, reviews agent diffs (agents do delete real
  behaviour by mistake: check every deletion that isn't plainly AI/cloud), runs the final gates,
  commits. Don't do bulk edits in the main session.
- **Opus 5.5 (senior engineer subagents):** review every developer/junior branch before the merge
  and take cross-file work. Hire them with `model: "opus"` (owner's rule, 2026-12-05).

**Team model (owner's rule, 2026-12-05): run the project like a company, quality and speed**
- The **lead** (the Opus main session) acts as the business owner: splits the work into small tasks,
  hires one agent per task, reviews, merges and commits. The lead does no bulk edits itself.
- **Roles** (one task per agent):
  - **Senior engineer** (Opus 5.5, `model: "opus"`; owner's rule, 2026-12-05): reviews every finished developer/junior branch against its ROADMAP
    text and the strip conventions, reads every risky deletion, reports findings to the lead before
    the merge; also takes cross-file work.
  - **Developer / engineer** (Sonnet): implements one item: a strip item, a Rust channel port, tests.
  - **Junior** (Haiku): one exactly specified task with step-by-step instructions (remove a
    dependency, delete a field, rename, scout callers, tick docs).
  - **Writer** (Haiku): docs changes with the exact text given by the lead.
  - **Tester** (Sonnet): runs the four gates (plus `cargo test --workspace`) on the merged tree and
    reports the first failure of each gate.
- **Run 5–10 agents at once.** Each gets its own git worktree (`isolation: "worktree"`) so no two
  agents edit the same tree; each commits on its worktree branch, never pushes. The lead merges the
  branches one at a time into the item branch, then hires a tester for the merged tree.
- **Worktree base (lesson, 2026-12-05).** Agent worktrees start from the default branch
  `claude/great-johnson-yfcc6q`, NOT from the lead's current branch. Before hiring worktree agents,
  merge the item branch into the main line and push, or tell each agent to first reset its worktree
  to `<item-branch>` (an auto-mode classifier may block that; then the lead applies the agent's diff
  as a patch). Agents never use the shared git stash; they use WIP commits.
- Tasks that change `package.json` only edit `package.json` in their worktree; the lead runs
  `pnpm install` once after merging, so `pnpm-lock.yaml` never conflicts.
- Every agent sends progress reports (rule below); seniors review before anything is merged.

**Discipline**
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
- **Many small subagents, not one big one (owner's rule, 2026-12-05).** Split every task into
  several subagents, one sub-task each (e.g. a read-only scout that lists callers, a deleter, a
  gate runner, a docs updater), so each agent's context stays small. The main session only plans,
  reviews and commits. Run them in parallel when the files are disjoint or each agent has its own
  git worktree (`isolation: "worktree"`); strip deletions in the shared tree still run one at a time.
- **Self-contained task briefs (owner's rule, 2026-12-05).** An agent must never need to read the
  whole repo. It reads only (1) the brief it was given and (2) the files the brief names. So:
  - Every brief (a subagent prompt, a ROADMAP item, the HANDOFF "Next task") contains: the goal in
    one line; the exact files to read, with line ranges where they are long; the exact files to
    edit or create; the commands to run; the "done when"; the gotchas that apply (copied in, not
    "see CLAUDE.md"); and what to report.
  - When you finish an item, rewrite the NEXT item's ROADMAP text and the HANDOFF "Next task" as such a
    brief, with what you learned (file paths, method names, traps). The next agent starts from it.
  - Docs say each fact once (DRY): a brief may copy a short rule it needs, but long reference material
    stays in one place and the brief names the file and section to read.
- One task per agent, a narrow prompt with exact file paths, and an explicit "done when".
  Parallel agents only on **disjoint files**; strip deletions run one at a time (their typecheck
  errors overlap).
- Never paste whole files or full logs into context: `grep`, `head`, `tail`, `wc -l`, `sed -n a,bp`.
  Pipe long command output to a file and grep it.
- Ask agents for a short report (sha + one line per item), not their transcript.
- Run the slow gates (compile, test-node ≈ 1–3 min) once per item, not after every edit.
- Prefer deleting to rewriting: deletion is cheap; re-creating a removed service is forbidden anyway.
- When the budget runs low: stop starting new items, stash unfinished work as `wip: <item>`,
  update "Current state" below, commit and push. A clean handoff beats half an item.
- Re-estimate after each level: record actual vs. estimated tokens in `docs/ROADMAP.md`.

## Strip conventions (decided 2026-12-02; follow them, don't re-decide)

- **Widely injected service → keep the interface plus its null implementation, delete the rest.**
  Examples: `ITelemetryService` → `NullTelemetryService` (`platform/telemetry/common/telemetryUtils.ts`),
  `IPolicyService` → `NullPolicyService` (`platform/policy/common/policy.ts`), `IRemoteAgentService`
  returning "no remote". Don't strip every call site of a no-op service.
- **Narrow service (a few callers, only served a removed feature) → delete it and the calling branch.**
  Example: `IDefaultAccountService`, `IChatEntitlementService`, `IWorkbenchAssignmentService`.
- **Extension API stays shaped.** `vscode.chat`, `vscode.lm`, telemetry env APIs, and proposed APIs a
  kept built-in extension calls (e.g. `agentsWindowConfiguration`, used by git) stay as inert no-ops.
- **Generic behaviour that lived inside removed code is kept.** Example: the experiment contribution
  also reloaded cached configuration defaults after extensions registered; that part was kept as
  `ConfigurationDefaultsReloadContribution` in `configurationService.ts`. Read a removed class before
  deleting it whole.
- **Tests:** delete tests of removed features; adapt tests of kept behaviour (e.g. replace the
  agent-host URI scheme with a plain `test-fs` scheme). Keep `ensureNoDisposablesAreLeakedInTestSuite()`
  calls even when the `store` variable is unused.
- **Unfinished work** is pushed, never left local: `git stash push -m "wip: <item>"` then
  `git push origin "stash@{0}:refs/heads/wip/<item>"`, and name the branch in "Current state".
- **Agents make mistakes in deletions.** The reviewer (main session) reads every non-AI deletion in
  `git diff` before committing (`git diff --stat`, then the risky files only).
- Local hooks on the owner's machine may block `git checkout -- <file>`; repair a file with an edit.

Read these before changing anything:
- `docs/ROADMAP.md`: the prioritized work list (levels, tasks, gates). **Start here.**
- `docs/PLAN.md`: the numbered steps, what's done, and what's next.
- `docs/ARCHITECTURE.md`: how the pieces fit together and which upstream file each part replaces.
- `docs/STRIPPED.md`: the removal checklist. Tick items off as you remove them.
- `docs/AUDIT.md`: what the original codebase does with Electron, in plain terms.
- `docs/WORKAROUNDS.md`: **every** workaround and extra script. The owner wants this list.
  Update it in the same commit as the change.
- `docs/DECISIONS.md`: owner decisions. Don't re-litigate them.
- `docs/PYTHON.md`: the Python support design (Ruff + ty).

## How to work here (owner's rules)

1. **Strip, port, test. Nothing else.** No features nobody asked for, no "for later" code, no
   speculative abstractions. Use the *ponytail* skill (lazy senior dev: the smallest complete
   change) and Pragmatic Programmer habits: tracer bullets, DRY, small steps, each one verified.
2. **Rust-heavy, minimal Node.** Main-process work goes in Rust (`src-tauri`). Node runs only
   what must be JavaScript: the extension host, extension management (shared process) and, for
   now, the terminal backend.
3. **Strip means delete.** Remove the folder, then fix every compile error by deleting the
   dependent code. Don't hide features behind flags, and don't leave stubs with fake logic. The
   exception is an *extension API* namespace that third-party extensions may touch (`vscode.chat`,
   `vscode.lm`, …): keep its shape as an inert no-op so those extensions fail gracefully.
4. **Keep what stays identical.** Kept workbench features should behave exactly like VS Code. When
   Rust replaces a main-process service, keep the **same IPC channel name, method names,
   argument shapes and error names**, so the TypeScript workbench doesn't change.
5. **Feature-detect.** The webview is WKWebView (WebKit), not Chromium. Gate Chromium-only APIs
   on capability checks.
6. **Never install or download Electron.** Use `ELECTRON_SKIP_BINARY_DOWNLOAD=1`. Native Node
   addons are built for plain Node, not the Electron ABI.
7. **Branding is Tenacity OSS / Continuum** everywhere user-visible. Keep Microsoft's MIT notice
   in `LICENSE.txt` and `ThirdPartyNotices.txt` (the license requires it).
8. **Commits:** small, imperative and scoped (`strip: remove chat contrib`,
   `main: port storage channel`, `python: add ty language server`). Each commit leaves the
   tree green for the checks below.

## Repo rules: small, simple, secure, open-source ready (owner's rules, 2026-12-15)

**Ponytail first (the most important rule).** Every agent, every task, uses the `ponytail` skill: the
smallest complete change, delete before you add, no speculative code. If a rule below seems to need
more code, the smaller option wins.

**Skills to use**
- `ponytail:ponytail`: always (coding, fixing, reviewing). `ponytail:ponytail-review` for reviews,
  `ponytail:ponytail-audit` at each level gate to find bloat and dead code.
- `pragmatic-programmer`: tracer bullets, DRY, small verified steps.
- `superpowers:systematic-debugging` for any bug; `superpowers:verification-before-completion` before
  saying anything is done (run the gates, show the result).
- `security-review` on every change to IPC channels, the `vscode-file` protocol, URL handling, process
  spawning, file access or Tauri capabilities; `security-audit` at each level gate.
- `ecc:rust-review` / `ecc:typescript-reviewer` agents for senior reviews.

**Keep the repo small and useful**
- After a branch is merged and pushed, the lead removes its worktree (`git worktree remove`) and deletes
  it (`git branch -d`, which refuses unmerged work). Keep at most ~10 live branches. Agents never leave
  `wip` work only on their machine (push a `wip/` branch).
- Never commit: build output (`out/`, `target/`, `.build/`), `node_modules` or their symlinks, logs,
  scratch files, editor state, large binaries. New generated files go in `.gitignore` in the same commit.
- Delete what's dead when you find it: unused files, assets, settings, tests of removed features.
  No new dependency for a few lines of code; remove a dependency when its last user goes.
- Docs say each fact once (DRY). Finished review notes and logs move to `docs/reviews/` or get deleted.

**Security (every change)**
- Validate at every trust boundary: IPC arguments from the renderer, `tenacity://` URLs, paths
  (normalize, allowed roots), anything from extensions or the network. Fail closed.
- No secrets, tokens or keys in the repo, ever. Credentials only through the OS keychain (3.6).
- Tauri capabilities and the CSP stay least-privilege; never widen them without a WORKAROUNDS row.
- Spawned processes get explicit args (`--` before user input), never a shell string.
- Run `cargo audit` and `pnpm audit` at each level gate; fix or record every high finding.

**Open-source ready (it will be published one day)**
- Keep the MIT license and Microsoft's notices (`LICENSE.txt`, `ThirdPartyNotices.txt`); new third-party
  code gets its notice in the same commit.
- Write code, comments, docs and commit messages for outside readers: no personal names, emails,
  machine paths (`/Users/...`), private URLs or internal chat in tracked files. Use `<repo>` / `~` instead.
- Before publishing: run the `ecc:opensource-sanitizer` agent (secrets, PII, internal references) and
  add README / CONTRIBUTING / SECURITY.md (the `ecc:opensource-packager` agent).

**Finish line.** When ROADMAP Level 9 is done, the owner runs an **ultrareview** with Claude Code
(`/code-review ultra` on the main branch: a multi-agent cloud review, user-triggered and billed; agents
can't start it). Its findings are fixed like the 2026-12-06 review, then the repo is sanitized and published.

## Repository layout

```
src/                 Workbench + shared TypeScript (from Code-OSS). Layers: common, browser, node,
                     electron-browser (renderer side, talks only via window.vscode),
                     electron-main (being replaced by src-tauri; delete as you port).
src-tauri/           Rust main process (Tauri 2 app, crate `tenacity`)
  src/lib.rs         app setup: window creation, protocol + IPC registration
  src/ipc.rs         renderer IPC: vscode:hello / vscode:message / named vscode:* channels
  src/protocol.rs    vscode-file:// (serves app files, allowed-roots check)
  tauri.conf.json    product name, bundle id, bundle settings
  capabilities/      Tauri permissions (vscode-file:// origin must be allowed explicitly)
crates/vscode-ipc/   VS Code's binary RPC protocol in Rust (value codec, framing, ChannelServer)
preload/preload.js   window.vscode for Tauri (replaces Electron's preload.ts)
extensions/          built-in extensions (being stripped; Python support will live here)
build/               Code-OSS gulp/TS build (Electron packaging parts are to be removed)
scripts/             helper scripts (see docs/WORKAROUNDS.md)
docs/                plan, architecture, audit, strip list, workarounds, decisions
```

## Architecture in one screen

```
Tauri app (Rust, src-tauri) = the main process
 ├─ window(s): WKWebView loading vscode-file://vscode-app/<root>/out/vs/code/electron-browser/workbench/workbench.html
 │    └─ preload/preload.js provides window.vscode (ipcRenderer, process, context, webFrame, …)
 ├─ vscode-file:// protocol (src-tauri/src/protocol.rs)
 ├─ IPC: one vscode_ipc::ChannelServer per window; services registered as Rust ServerChannels
 └─ spawns Node only for: extension host · shared process (extension mgmt / Open VSX) · pty host
```
The details, and the mapping from each upstream `electron-main` service to its Rust module, are in
`docs/ARCHITECTURE.md`.

## Commands

```bash
# Rust: test everything (IPC codec/server, protocol)
cargo test --workspace

# Run the app (needs the workbench compiled into out/, see PLAN step 2)
cargo run -p tenacity                 # TENACITY_APP_ROOT=<dir> overrides where out/ is read from

# Compile the TypeScript workbench (after `pnpm install`, see PLAN step 2)
ELECTRON_SKIP_BINARY_DOWNLOAD=1 pnpm install
pnpm run compile

# Upstream checks to keep green while stripping
pnpm run valid-layers-check
pnpm run typecheck-client

# What still depends on Electron (must shrink to zero)
node scripts/audit-electron-usage.mjs > docs/electron-api-inventory.md
```

## Toolchain

- Node **24.22.3** (`.nvmrc`; any 24.x at or above it works, e.g. `brew install node@24`, keg-only), pnpm via corepack (`corepack enable`), Rust stable (≥ 1.89, edition 2024; `File::lock` in launch.rs).
- macOS: Xcode command-line tools. Nothing else is needed for Tauri.
- CI: `.github/workflows/macos.yml` (cargo test + build on macos-latest). The repo is private,
  so macOS minutes bill at 10×. Keep the workflow lean and path-filtered.

## Current state and how to continue (read this first)

**Platform focus: macOS only for now.** Don't write or fix Windows/Linux-only code paths. When a
deleted feature leaves a win32/linux-only branch behind, delete that branch too.

**The prioritized work list is `docs/ROADMAP.md`. Do its lowest unfinished level first.**
How to add a Rust channel in detail: `src-tauri/src/services/README.md`.

Status as of 2026-12-06 (details per step in `docs/PLAN.md`):
- **Done:** steps 1, 2 and 5 (gate 2.9); **step 3 (strip)** and **step 4 (branding)**; all of ROADMAP Level 1;
  step 5.1 (`vscode:windowConfig`, `vscode:fetchShellEnv`); step 5.2 (`logger`, `storage`, `localFilesystem`);
  ROADMAP 2.1-2.7 (2026-12-05): tracer on the stripped workbench, `nativeHost` startup methods
  (dialogs done in 3.1, W38), `userDataProfiles`, `workspaces`, `keyboardLayout`, `menubar`; logo and app icon.
  The window opens a folder, restores the editor and shows the native menu bar; the tracer log has 0
  `NotImplemented` lines. Gates at the last run: typecheck 0, layers OK, compile OK, test-node only the 14
  known "Extension Gallery Service" failures, cargo test 26 passed.
- **Level 2 done:** ROADMAP 2.9 gate passed 2026-12-05 (owner by hand: edit, save, quit, reopen).
- **Level 3 progress (2026-12-06):** 3.1-3.10 code done and reviewed (3.6 is Codex's). 3.10 multiple windows is on `claude/3.10-windows` and is merged into the main line only after the owner's 9 hand checks in `docs/HANDOFF.md` pass. Owner checks pending in the AUDIT "Step 6 checklist" (3.11); 3.8/3.9 are tested after Level 8 packaging. New item 3.12 (storage broadcast between windows) is open. Manual GUI gates go to the owner: scripted keystrokes don't reach the webview.
- **Level 4 progress (2026-12-06):** done and reviewed: 4.1 slice 1 (Rust MessagePort broker, W50), 4.2a (`extensionHostStarter` channel, not registered yet), 4.3 (Node port shim), 4.4 (pty host under Node plus the `localPty` channel, W48) and 4.5 (file watcher in Rust). **Next task: 4.2b** (register `extensionHostStarter` and give the extension host its MessagePort), then the 4.6 gate. Gates on `bcb01b0f`: typecheck 0, layers OK, compile OK, test-node 10,379 passing plus the 14 known failures, cargo test 74+11, build 0 warnings, tracer 0 `NotImplemented`.
- **Review 2026-12-06:** a full Opus review found 73 issues (4 high). All fixes are done, senior-reviewed and merged into `claude/3.10-windows` (2026-12-15), and 3.12 is done with them. A second round (2026-12-15) fixed the known errors, including the 14 old "Extension Gallery Service" failures, and stripped the layout chat part and GitHub connectors. Gates on the merged tree: typecheck 0, layers OK, compile OK, test-node 10,334 passing / **0 failing** (the "14 known failures" exception elsewhere in this file no longer applies), cargo test 86 + 16, build 0 warnings. New error candidates: docs/HANDOFF.md "Now".
- **Dead-code cleanup done (2026-12-05, owner's request):** Settings Sync leftovers, 13 built-in extensions,
  Markdown rich-link cards + `linkPresentation` API, policy plumbing + `PolicyConfiguration`, Copilot mission
  control, agents window, sessions-window mode. Gates after it: typecheck 0, layers OK, compile OK, test-node
  10,371 passing + the 14 known failures, cargo test 26 passed, tracer 0 `NotImplemented`.
- Kept on purpose: `IEditSessionIdentityService` (the git extension uses it); `IRemoteAgentService`,
  `platform/remote`, `services/remote`; `platform/github` (the extension API's GitHub bridge uses it).
- Branding left on purpose: theme IDs, extension-author schema text, the `Code - OSS Dev` fallback in
  `product.ts`, comments, license files; `scripts/code-oss-launcher` still mentions code-oss-dev.
  Docs links to code.visualstudio.com keep the name "VS Code".
- **Open questions for the owner:** none (all answered 2026-12-05, see `docs/DECISIONS.md`).
- **Compared with upstream Code-OSS 1.150.0** (the initial commit `9e39aa22`): files 21,691 -> 9,263,
  `src/` TypeScript files 12,434 -> 5,161, built-in extensions 97 -> ~80. `base/` and `editor/` are
  untouched. Electron code is still present (deleted per channel as Rust replaces it, STRIPPED
  group 4) but never runs.
- **Token calibration** (2026-12-05 actuals, subagent tokens): a strip item costs ~70-170k Sonnet tokens
  (1.4a 93k, 1.4b 170k, 1.4c 104k, 1.5a 85k, 1.5b 68k); Haiku juniors ~55-70k each. All of Level 1's
  remainder plus step 4 cost about 1.3M. Whole remaining project: ~11-28M tokens.

### Setup on a new Mac (once)
```bash
brew install node@24                                   # keg-only; any 24.x >= .nvmrc works
export PATH="/opt/homebrew/opt/node@24/bin:$PATH"      # needed in EVERY new shell
corepack enable                                        # if pnpm is missing: npm i -g corepack first
export ELECTRON_SKIP_BINARY_DOWNLOAD=1 PLAYWRIGHT_SKIP_BROWSER_DOWNLOAD=1
pnpm install                                           # ~3 min cold
pnpm run compile                                       # ~1 min, writes out/
cargo test --workspace                                 # Rust tests
```
If `cargo` or `pnpm` fails with "Could not resolve host", it's a transient DNS problem: retry.

### Finishing the strip (step 3): DONE 2026-12-05, kept as reference
1. Work on `claude/great-johnson-yfcc6q`. Read the progress log at the end of `docs/STRIPPED.md`.
   Delete one unchecked STRIPPED.md item at a time.
2. Loop: `pnpm run typecheck-client` (≈15 s), then fix the errors **by deleting** the code that
   used removed features (CLAUDE.md rule 3). Don't re-create deleted types, constants or services
   to make errors go away. If an error is in a feature that STRIPPED.md group 2 or 3 removes,
   delete that feature instead of patching it.
3. Don't run `pnpm run compile` until typecheck is at 0 errors: a transpile of half-deleted
   sources leaves `out/` with broken imports (the app then shows an empty window with
   "Importing a module script failed").
4. Gates, all required: `pnpm run typecheck-client` = 0 errors; `pnpm run valid-layers-check`
   passes; `pnpm run compile` exits 0; `pnpm run test-node` has no failures except the 14 known
   ones in "Extension Gallery Service" (they failed before the strip too).
5. Commit each item once the gates pass (`strip: remove <item>`), tick it in `docs/STRIPPED.md`. Push.

### Continuing step 5 (the tracer bullet)
The method: run the app, read what breaks, port exactly that, repeat.
```bash
pnpm run compile                                   # after any change under src/
cargo build -p tenacity
./target/debug/tenacity /path/to/some/folder 2> /tmp/tenacity.log &   # opens that folder
sleep 15; pkill -f target/debug/tenacity
grep -v "^vscode-file" /tmp/tenacity.log | head -40
```
Read the log:
- `[renderer] …` lines are the workbench's console errors (debug builds only, W28). The first
  one is usually the real problem.
- `NotImplemented … 'nativeHost.someMethod'` (or another channel) means: port that method next.
- `ignoring IPC message on unported channel 'vscode:…'` is a named channel the window sent;
  port it if the workbench needs it.
- To see the window yourself, Safari → Develop → (this Mac) → Tenacity opens the Web Inspector.

**Next up:** ROADMAP 4.2b (step 5 is done). The channels now in Rust are the ones registered in
`src-tauri/src/ipc.rs` -> `vscode_hello`. Add a missing method when the tracer names it.

### How a Rust channel is added (pattern to copy)
1. Read the upstream TS **client** to see exactly which commands and events it sends.
2. Add `src-tauri/src/services/<name>.rs` implementing `vscode_ipc::ServerChannel`
   (`services/logger.rs` is the smallest example). Same channel name, command names, argument
   and return shapes, and error *names* as upstream.
3. Register it in `src-tauri/src/ipc.rs` → `vscode_hello`.
4. Add a unit test for any non-trivial logic. `cargo test --workspace` must pass.
5. Any deliberate difference from upstream gets a `// shortcut: …` comment and a row in
   `docs/WORKAROUNDS.md`. Commit with a message like `main: port nativeHost channel`.

### Rules for AI agents working here
- Read `docs/PLAN.md`, `docs/DECISIONS.md` and `docs/WORKAROUNDS.md` before changing anything.
- Never commit a tree that fails its gate to `claude/great-johnson-yfcc6q`; use a `wip/...`
  branch for unfinished work.
- Never install or download Electron. Never edit `LICENSE.txt` / `ThirdPartyNotices.txt`.
- Update `docs/PLAN.md` (status), `docs/WORKAROUNDS.md` and this section in the **same commit**
  as the change, so the next person always finds the docs current.
- If something isn't covered by `docs/DECISIONS.md`, ask the owner instead of deciding.

## Gotchas already found

- Tauri treats `vscode-file://` as a *remote* origin: IPC from it only works because
  `capabilities/workbench.json` lists it under `remote.urls`. Verify this on macOS first.
- Tauri invokes can complete out of order, so the preload sends RPC frames one at a time
  (queue). Batch them if profiling shows a problem.
- `platform.ts` decides "native vs web" from `window.vscode.process`, and "Electron" from
  `process.versions.electron`. The preload leaves `electron` out on purpose.
- `vscode-ipc` ints are 32-bit and VQL-encoded with `>>>` semantics (negative = 5 bytes). Tests
  pin the exact bytes.
- WebKit has no `requestIdleCallback`; the workbench CSP had to allow Tauri's `ipc:` scheme
  (W20, W21). Expect more Chromium-only APIs: gate them on a capability check (rule 5).
- Debug builds run the workbench "out of sources" (W22): `workbench-dev.html`, `VSCODE_DEV=1`,
  and CSS loaded through an import map built from `cssModules`. If CSS is missing, check that.
- In dev, user data lives in `~/Library/Application Support/tenacity-oss-dev` (was upstream's fixed dev
  name, `userDataPath.ts`; Rust copies it in `window_config.rs`). Delete that folder for a clean
  start. TS and Rust must keep the same name (renamed from `code-oss-dev`).
- A Tauri command that is a plain `fn` runs on the main thread. Make it `async fn` if it can block
  (see `vscode_invoke`).
