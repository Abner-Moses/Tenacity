# Workbench features: one folder per feature

**What it is.** `src/vs/workbench/contrib` holds what users see inside the window: explorer, search, source control,
debugger, terminal, tasks, testing, notebooks, settings editor. The largest are notebook (65,600 lines without tests),
debug (36,300), terminal (25,100 plus 17,900 for its add-ons), testing (20,900) and extensions (20,800). All inherited.

**Is the shape right?** Yes. A feature is a folder that registers itself; removing a feature means removing its folder and
one import. That is what made the strip possible. The excess is code inside kept features that served removed ones.
Unloaded files: [unreachable-files.md](unreachable-files.md).

### FEAT-1: Settings editor code for recommended extensions that are never configured

`src/vs/workbench/contrib/preferences/browser/settingsEditor2.ts:1388-1489`, `src/vs/workbench/contrib/preferences/common/preferences.ts:128-180` · inherited · about -200 lines · risk: low

- **Now:** each settings update runs a 90-line loop that mixes "install this extension" entries into the settings list.
  The data comes from `extensionRecommendations` in `product.json`, filtered by `onSettingsEditorOpen`. Our `product.json`
  has no `extensionRecommendations`, so the function returns nothing and the loop never runs.
- **Simpler:** delete the function, the loop, and then what only they feed: `dismissedExtensionSettings`,
  `setAdditionalGroups`, `displayExtensionId` and the "manage extension" row.
- **Callers and risk:** `onConfigUpdate` drops from 239 to about 140 lines and no longer waits for a network answer in
  the middle.
- **Check:** `pnpm run typecheck-client`; open Settings, search, change a value, install an extension with settings.

### FEAT-2: Notebook cells still reserve room for chat

`src/vs/workbench/contrib/notebook/browser/viewModel/codeCellViewModel.ts:68-80`, `src/vs/workbench/contrib/notebook/browser/viewModel/markupCellViewModel.ts:48-57`,
`src/vs/workbench/contrib/notebook/browser/notebookEditorWidget.ts:7`, `:21`, `:922-927`, `src/vs/workbench/contrib/notebook/browser/media/notebookCellChat.css`,
`src/vs/workbench/contrib/notebook/browser/media/notebookChatEditorOverlay.css` · inherited · about -450 lines · risk: low

- **Now:** both cell models have a `chatHeight` that is added into every height calculation. Nothing sets it, so it is
  always 0. The two style files have 411 lines; 67 of their 69 rules match class names that no code creates.
- **Simpler:** delete `chatHeight` everywhere (31 lines in five files), both style files except the two live rules, and
  the chat style in the widget. `notebookChatEditController.css` is still used by the diff view: keep it.
- **Check:** `pnpm run typecheck-client`; open a notebook, run a cell, resize it, scroll past long output.

### FEAT-3: Finding the typed folder in terminal completion

`src/vs/workbench/contrib/terminalContrib/suggest/browser/terminalCompletionService.ts:323-403` · inherited · about -35 lines · risk: medium

- **Now:** `resolveResources` is 391 lines and eleven levels deep. The part that turns the typed text into a folder checks
  "does it exist, else stop" in four copies of the same `try`/`catch`. By the time the `switch` runs, the relative case is
  already decided, so its `case 'relative'` does nothing.
- **Simpler:** choose the folder first, then check it once:
  ```ts
  if (type === 'relative') {
    folder = typedNothing || isCurrentFolder || matchesEndOfCwd ? cwd : URI.joinPath(cwd, typed);
    if (!typedNothing) { try { await this._fileService.stat(folder); } catch { return undefined; } }
  }
  ```
  Move it with the "tilde" and "absolute" cases into its own method. Leave the Windows branches for later.
- **Callers and risk:** completion while typing a path; the edge cases are `./`, a folder that matches the end of the
  current one, and spaces written as `\ `.
- **Check:** `terminalCompletionService.test.ts` covers these cases.

### FEAT-4: Inline values in notebooks: one block twice, and the cell text split again per variable

`src/vs/workbench/contrib/notebook/browser/contrib/notebookVariables/notebookInlineVariables.ts:203-221`, `:260-306`, `:308-326` · inherited · about -20 lines · risk: low

- **Now:** the 19 lines that turn values into decorations are written twice in `updateInlineVariables`, word for word. In
  the fallback, `document.getValue().split('\n')` (`:267`) runs once per variable, although the text does not change.
- **Simpler:** build `lineDecorations` in either branch and convert it once after them. Move the split above the loop.
- **Possible bug here:** variable names go into a regular expression unescaped (`:262`). A name with `$` (legal in
  JavaScript and R-like kernels) will not match; `escapeRegExpCharacters` in `src/vs/base/common/strings.ts` fixes it.
- **Check:** set `notebook.inlineValues` to `on` and run a cell with three variables; notebook inline value tests.

## Looks odd, leave alone

- `webviewPreloads` (`src/vs/workbench/contrib/notebook/browser/view/renderers/webviewPreloads.ts:92`) is one function of 3,077 lines because it is turned
  into text and sent into the webview. It cannot import anything.
- `registerTerminalActions` (`src/vs/workbench/contrib/terminal/browser/terminalActions.ts:296`, 1,115 lines) and the
  registrations in `extensions.contribution.ts:629` are lists of commands.
- The terminal colour parser exists twice (`contrib/debug/browser/debugANSIHandling.ts:23` and
  `extensions/notebook-renderers/src/ansi.ts:11`). The second runs inside a webview and cannot import the first.
- `findGroup` in the settings editor walks a tree of groups by calling itself. Right form, small depth.

## Decision to revisit, with its cost

`src/vs/workbench/contrib/modernUI` (5,600 lines, mostly CSS) is the rounded layout we turned off by default (W61). Users
can still turn it on. If the flat layout is the product, the folder and its class names elsewhere can go.

## Coverage

Read: the functions above. Ranked by length and nesting but not read: `backLayerWebView.ts:590`, `terminalTaskSystem.ts:922`,
`terminalSuggestAddon.ts:522`, `debugEditorContribution.ts:765`, `notebookCellMatching.ts:53`. The other features (search,
source control, testing, comments, merge editor, files) were only measured.
