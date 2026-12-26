# Platform services: the shared building blocks in TypeScript

**What it is.** `src/vs/platform` holds services that several parts of the program use: files, settings, storage,
keybindings, themes, logging, extension management, the terminal back end. 84 folders, 119,000 lines without tests.
Each service is an interface plus one class per place it can run. All of it is inherited.

**Is the shape right?** Yes. The interface and the class look like needless doubling, but here they earn it: Rust
replaced the main-process classes and the callers did not change. The excess is inside a few files that
grew for features we removed. Files the app never loads are in [unreachable-files.md](unreachable-files.md) and not
repeated here.

### PLAT-1: A popup list with 68 options nobody sets

`src/vs/platform/actionWidget/browser/actionList.ts:66-125`, `:129-262`, `:765-969` · inherited · about -1,500 lines · risk: medium

- **Now:** the list behind the light bulb menu is 3,883 lines. Its item and option types have 117 fields. Eight files use
  it (code actions, paste options, dropdowns, debug toolbar, terminal quick fix, folder picker) and 68 of the fields appear
  in none of them: 35 of 46 list options (`onType` `:783`, `collapsedByDefault` `:796`, `headerText` `:922`, …), 14 of 39
  item fields and 14 of 15 hover fields. They served the chat model picker, which is gone.
- **Simpler:** delete the unset fields and the branches that read them. The largest functions exist mostly for them:
  `_showSubmenuForElement` (`:2914`, 382 lines, seven levels deep), `renderElement` (`:464`, 263 lines),
  `_applyFilter` (`:1640`, 202 lines), `onListHover` (`:3504`).
- **Callers and risk:** an unset option is `undefined`, so its branch never runs. "Appears in none" was a name search in
  the eight files; the type checker confirms each removal. Later upstream changes to this file will conflict.
- **Check:** `pnpm run typecheck-client`; light bulb menu, paste options, terminal quick fix with keyboard and screen reader.

### PLAT-2: A 665-line diagnostics service used for one list of file extensions

`src/vs/platform/diagnostics/node/diagnosticsService.ts:36-215`, `:295`, `:334`, `:363`, `:583` · inherited · about -600 lines · risk: low

- **Now:** the service can report system, performance and workspace statistics for the removed process explorer and issue
  reporter. Only `getWorkspaceFileExtensions` (`:563`) still has a caller, language detection
  (`src/vs/workbench/services/languageDetection/browser/languageDetectionWorkerServiceImpl.ts:97`).
- **Recursion a loop replaces:** `collect` (`:95`) calls itself for each folder inside a hand-made promise that counts
  pending entries, although it waits for each folder before the next. A list of folders still to visit does the same:
  ```ts
  const todo = [folder];
  while (todo.length && seen < 20_000) {
    const dir = todo.pop()!;
    for (const entry of await readdir(dir, { withFileTypes: true }).catch(() => [])) { /* push folder or count extension */ }
  }
  ```
- **Simpler:** keep that one method with the loop, the ignored folder names and the 20,000 file limit. Delete the rest of
  the file and of `diagnostics/common`.
- **Callers and risk:** unreadable folders must stay silent, as above, and the result must stay sorted by number of files:
  the caller takes the first twelve.
- **Check:** `pnpm run typecheck-client`; paste code into an untitled file and see the language detected.

### PLAT-3: The shared process still collects Linux desktop details for telemetry

`src/vs/code/electron-utility/sharedProcess/sharedProcessMain.ts:97-99`, `:162`, `:385-422` · inherited · about -45 lines plus three helper files · risk: low

- **Now:** `reportClientOSInfo` reads the Linux release, desktop and display protocol and sends them to a telemetry
  service that drops everything. It runs only on Linux, which is out of scope.
- **Simpler:** delete the method, its call and the three imports. Then `base/node/osReleaseInfo.ts`,
  `base/common/desktopEnvironmentInfo.ts` and `base/node/osDisplayProtocolInfo.ts` have no user left here.
- **Check:** `pnpm run typecheck-client`.

## Looks odd, leave alone

- **The parser for `when` conditions** (`contextkey/common/contextkey.ts`) calls itself for brackets. That is the right
  form for nested conditions; a loop would need its own stack.
- **`setActions` in `actions/browser/toolbar.ts:136`** is long, but each step handles a real case.
- **`removeDuplicateRequests` in `files/node/watcher/parcel/parcelWatcher.ts:663`** is two clear passes.

## Decision to revisit, with its cost: the GitHub client

`src/vs/platform/github` is 18,000 lines plus 18,000 lines of tests, the largest folder in `platform`. It is kept for the
extension API. But that API is the private module `@vscode/internal-github`
(`src/vs/workbench/api/common/extHostGitHub.ts:177`), which is made for Microsoft's own built-in extensions, and no
extension in this repository imports it. The only other user is an anonymous issue search in
`src/vs/workbench/contrib/extensions/electron-browser/extensionsSlowActions.ts`. Deleting the client, its service, the
two API files and the 1,701-line YAML parser only it uses (`src/vs/base/common/yaml.ts`) would remove about 40,000 lines
with tests. Risk: low for the app. It needs the owner's word, because the project rules name this folder as kept.

## Coverage

Read: diagnostics, parts of the action list, toolbar, watchers, context key parser. The other folders were only measured
(length, branches, nesting) and searched for callers; most of their code was not read.
