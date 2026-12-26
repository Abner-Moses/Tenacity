# Workbench shell: window layout, editor area, settings

**What it is.** The frame around everything else: title bar, side bars, panel, status bar, editor tabs and groups, plus
77 folders of workbench-wide services (settings, themes, text files, history). `src/vs/workbench/browser` (76,500 lines),
`common` (10,200), `services` (112,900), `electron-browser` (3,900), without tests. All inherited.

**Is the shape right?** Yes. One class per part, one folder per service. The excess is features inside kept classes that
lost their last user. Unloaded files: [unreachable-files.md](unreachable-files.md).

### SHELL-1: A sidebar inside the modal editor that nobody fills

`src/vs/workbench/browser/parts/editor/modalEditorPart.ts:167-180`, `:1048-1159`, `src/vs/workbench/browser/parts/editor/editorParts.ts:116-117`, `:306-309`, `:328-329`, `:663-664`, `:677-678`,
`src/vs/workbench/browser/parts/editor/editorCommands.ts:1579`, `src/vs/platform/editor/common/editor.ts:396`, `:499-522` · inherited · about -250 lines · risk: low

- **Now:** Settings and extension pages open in a centred overlay. The overlay can show a resizable sidebar with its own
  toggle button, command, saved width and saved visibility. The content must come from the option `sidebar`
  (`IModalEditorSidebar`). No code passes it. The only caller that passes modal options at all,
  `src/vs/workbench/contrib/extensions/browser/extensionsViewer.ts:126`, passes `navigation`.
- **Simpler:** delete the option, `createSidebar`, the toggle command and the saved state. Old saved state is ignored.
- **Callers and risk:** `create` (`:197`) is an 850-line function with 119 branches; this takes a good part of them out.
  Splitting what remains gains nothing: it builds one dialog from top to bottom.
- **Check:** `pnpm run typecheck-client`; open Settings and an extension, resize, maximize, press Escape and Tab.

### SHELL-2: The same table of error messages written three times

`src/vs/workbench/services/configuration/common/configurationEditing.ts:382-463` · inherited · about -40 lines · risk: low

- **Now:** `toErrorMessage` handles "file is invalid", "file has unsaved changes" and "file changed on disk" with three
  copies of the same structure: first tasks, launch or MCP, then a `switch` over four targets, with the same nine-line
  lookup of the workspace folder name in each.
- **Simpler:** move the folder name lookup into one small method and call it three times. Keep the message strings where
  they are: the translation tool needs literal text, so a table of messages would be harder to read, not easier. The MCP
  branches go with [BOUND-5](boundaries.md).
- **Check:** `pnpm run test-node` (`configurationEditing.test.ts`).

### SHELL-3: A loop limit that never triggers

`src/vs/workbench/services/languageDetection/browser/languageDetectionWorkerServiceImpl.ts:99-107` · inherited · -4 lines · risk: none

- **Now:** the loop adds languages only while `count < TOP_LANG_COUNTS`, then checks `count > TOP_LANG_COUNTS` to stop.
  That can never be true, so the loop always walks the whole list and only skips the work.
- **Simpler:** `if (langId) { this.workspaceLanguageIds.add(langId); if (++count === TOP_LANG_COUNTS) { break; } }`. Same
  result.
- **Check:** type checker and a look at the language picker.

### SHELL-4: Thirty lines of telemetry at the end of "Reopen Editor With"

`src/vs/workbench/browser/parts/editor/editorCommands.ts:963`, `:1040-1066` · inherited · about -35 lines · risk: none

- **Now:** after reopening, the command describes the event in two type declarations and sends it to a telemetry service
  that drops it.
- **Simpler:** delete the block and its service lookup. See "telemetry calls" in the [README](README.md) for the same
  pattern elsewhere.
- **Check:** type checker.

## Looks odd, leave alone

- `registerCloseEditorCommands` (`editorCommands.ts:790`, 300 lines) is nine separate registrations in a row. Long, simple.
- `fillEditorsDragData` (`src/vs/workbench/browser/dnd.ts:499`, 179 lines) fills one drag event in clear stages.
- `evaluateSingleVariable` (`src/vs/workbench/services/configurationResolver/common/variableResolver.ts:117`) is one `switch` over variable names.

## Coverage

Read: the functions above. Only measured, not read: `layout.ts` (3,667 lines), `multiEditorTabsControl.ts` (3,166 lines),
`viewPaneContainer.ts`, `editorStatus.ts`, theme parsing, and most of `services`.
