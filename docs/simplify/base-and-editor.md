# Editor and base library

**What it is.** `src/vs/editor` (209,700 lines without tests) is the text editor, also published by Microsoft as "Monaco".
`src/vs/base` (106,400) is the toolbox under everything: lists, trees, buttons, files, processes, events. All inherited and
nearly untouched: 32 changed files since the import.

**Is the shape right?** Yes, and it is the part to touch least. Upstream improves it every month, and an unchanged copy
merges for free. So only three kinds of finding are worth it here: whole features that cannot run, code for other systems,
and one function that is far too tangled. Unloaded files: [unreachable-files.md](unreachable-files.md).

### EDIT-1: Two experimental graphics-card renderers, one of which cannot start (both deleted)

`src/vs/editor/browser/viewParts/editorViewGpu/editorViewGpu.ts:464`, `src/vs/editor/browser/gpu/viewGpuContext.ts`,
`src/vs/editor/browser/view.ts:266-316`, `src/vs/editor/common/config/editorOptions.ts:1448` · inherited · about -10,000 lines, 1,900 test lines more · risk: medium

- **Now:** `editor.experimentalGpuAcceleration` is `off` by default. `editorView` loads the package
  `@vscode/editor-view`, which is private to Microsoft's build and not in our `package.json`: 4,700 lines that can only
  end in an error and the normal renderer. `on` uses a second renderer (5,200 lines, `browser/gpu`, `viewLinesGpu`,
  `rulersGpu`). Its two strategies, `fullFileRenderStrategy.ts:239` and `viewportRenderStrategy.ts:194`, are near copies:
  about 100 lines differ out of 300.
- **Simpler:** delete the `editorView` renderer now; nobody can use it. Decide about `on`: if no one tests it in WKWebView, delete it
  too, with the setting and `contrib/gpu`. If it stays, move the shared loop of the two strategies into their base class.
- **Callers and risk:** `view.ts` chooses the renderer and gets shorter. It changes in upstream often, so expect a merge conflict there.
- **Check:** `pnpm run test-node`; edit, scroll, select, minimap, rulers, bracket lines.

### EDIT-2: Monaco as a product (the decision BUILD-7 asks for)

`src/vs/editor/standalone/`, `src/vs/editor/editor.api.ts:1`, `src/vs/monaco.d.ts:1`, `build/lib/monaco-api.ts:1`,
`build/gulpfile.editor.ts:301`, `build/gulpfile.ts:45` · inherited · about -18,000 lines · risk: low

- **Now:** 33 files make the editor usable on other people's web pages, `monaco.d.ts` (8,853 lines, generated) describes
  that product, and every `pnpm run compile` checks both. The app loads none of it.
- **Recommendation: delete it**, together with BUILD-7. These files are only added to by upstream, so a merge conflict is
  a file to delete again, not code to reconcile.
- **Keep:** `src/vs/editor/common/standalone/standaloneEnums.ts`. Despite its name and its "generated" header three app
  files use it. Without the generator it is an ordinary file.
- **Check:** `pnpm run compile` (it also gets faster), `pnpm run test-node`.

### EDIT-3: The light bulb search is one function thirteen levels deep

`src/vs/editor/contrib/codeAction/browser/codeActionModel.ts:225-406` · inherited · about -30 lines · risk: medium

- **Now:** `_update` holds an async function inside a constructor call inside an `if`. In it: `else if (!foundQuickfix)`
  (`:278`) after `if (foundQuickfix)` is just `else`; the loop that attaches markers to "fix all" actions is written twice
  (`:270-274`, `:309-313`); and the last two branches (`:360-367` and `:369-374`) do exactly the same.
- **Simpler:** drop the duplicate branch and the extra condition, move the marker loop into a small function, and move the
  "look for fixes elsewhere on the line" part (`:280-350`) into its own method. The rest then reads top to bottom.
- **Callers and risk:** the disposal in `finally` must stay around both parts, or code actions leak.
- **Check:** `codeActionModel.test.ts`; light bulb on a line with two errors, with the cursor on neither.

### EDIT-4: Listing processes for three systems

`src/vs/base/node/ps.ts:99-157`, `:161-201`, `:203-235`, `src/vs/base/node/ps.sh:1`, `src/vs/base/node/cpuUsage.sh:1` · inherited · about -210 lines · risk: low

- **Now:** `listProcesses` (232 lines) has a Windows part, a Linux part with two shell scripts, and asks `which ps` before
  every call. The terminal calls it to see whether a shell has a running child
  (`src/vs/platform/terminal/node/childProcessMonitor.ts:99`); the other caller goes with [PLAT-2](platform-services.md).
- **Simpler:** keep the macOS path and call `/bin/ps` directly. That is one process less per check.
- **Callers and risk:** Windows is planned for later. Its part is easy to take back from upstream then.
- **Check:** `ps.test.ts`; close a terminal while `sleep 100` runs in it: the warning must appear.

## Looks odd, leave alone

- **Long loops in hot paths:** `_renderLine` (`viewLineRenderer.ts:1021`), `compose` (`common/core/edits/textEdit.ts:217`), the line break
  computers, the piece tree. Every keystroke runs them; they are written for speed.
- **Recursion that is right:** the diff algorithm (`src/vs/base/common/diff/diff.ts:654`) splits a problem in halves, and
  the JSON parser follows nested values. Loops would need a hand-made stack.
- **`getEditOperations` in `shiftCommand.ts:103`** has two similar loops, with and without tab stops. They differ in the
  details that matter.

## Coverage

Read: the four findings above and `shiftCommand.ts`. Ranked by length and nesting but not read: the other 300,000 lines.
No claim is made about them.
