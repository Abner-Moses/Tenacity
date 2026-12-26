# Features, and how to remove one

Each workbench feature is a folder in `src/vs/workbench/contrib`. This page says which ones you can delete on their own and
what holds the others in place. Lines exclude tests. "Needs" and "used by" are imports between feature folders; `api` means
`src/vs/workbench/api` (the extension API) imports it. Links by string (command ids, `when` clauses, CSS) were not checked.
Measured 2026-12-26.

## Remove a feature

1. Delete its folder.
2. Delete its import lines in `src/vs/workbench/workbench.common.main.ts` and `workbench.desktop.main.ts`.
3. Run the type check and delete what it reports, then the other checks (`DEVELOPING.md`).
4. Search for its command ids and settings: `git grep "workbench.action.<name>"`.

## On their own: nothing imports them

| feature | lines | needs |
|---|---|---|
| authentication | 935 | extensions |
| codeActions | 229 | |
| commands | 157 | |
| dropOrPasteInto | 235 | |
| emmet | 178 | |
| encryption | 48 | |
| externalTerminal | 338 | files, terminal |
| folding | 104 | |
| inlayHints | 210 | |
| keybindings | 439 | |
| keybindingsExport | 228 | |
| languageDetection | 146 | notebook |
| languageStatus | 599 | |
| limitIndicator | 255 | |
| list | 117 | |
| localHistory | 1,152 | timeline |
| localization | 493 | extensions |
| logs | 601 | |
| mediaPreview | 3,405 | customEditor, files, webview, webviewPanel |
| modernUI | 4,834 | |
| namedLayouts | 1,027 | |
| opener | 62 | files |
| performance | 1,366 | codeEditor, files, terminal |
| quickaccess | 669 | debug, terminal |
| relauncher | 274 | |
| sash | 201 | webview |
| scrollLocking | 253 | |
| splash | 266 | |
| themes | 1,377 | extensions |
| welcomeGettingStarted | 6,069 | accessibility, markdown, notebook, terminal, webview |
| welcomeViews | 411 | |
| welcomeWalkthrough | 1,334 | markdown |
| workspaces | 1,307 | files |

## They register a service other code uses

Move the service, or give it a null version, before you delete the folder.

| feature | lines | service (files outside that use it) | needs |
|---|---|---|---|
| accessibilitySignals | 607 | `IAccessibilitySignalService` (35) | accessibility, debug |
| output | 3,361 | `IOutputService` (10) | accessibility, markers |
| inlineCompletions | 355 | `IRenameSymbolTrackerService` (4) | |

## Only the extension API uses them

Make their API part an inert no-op, so extensions that call it still load.

| feature | lines | needs |
|---|---|---|
| callHierarchy | 1,153 | |
| typeHierarchy | 1,131 | |
| git | 237 | |
| url | 714 | |
| webviewView | 464 | webview |

## A few users to cut first

| feature | lines | needs | used by |
|---|---|---|---|
| bulkEdit | 3,668 | notebook | notebook, interactive, replNotebook, api |
| comments | 13,135 | accessibility, codeEditor, notebook, snippets | notebook, accessibility, api |
| customEditor | 2,653 | notebook, webview, webviewPanel | mediaPreview, codeEditor, api |
| externalUriOpener | 528 | | search, api |
| format | 594 | extensions, scm | codeEditor, notebook |
| interactive | 2,253 | notebook, replNotebook, 4 more | replNotebook, api |
| markdown | 473 | | extensions, both welcome features |
| markers | 4,523 | accessibility | tasks, output, debug |
| mergeEditor | 8,767 | accessibility, codeEditor, preferences | notebook, api |
| multiDiffEditor | 2,861 | accessibility, files, scm | notebook, scm, timeline, api |
| outline | 949 | files | notebook |
| preferences | 17,479 | accessibility, codeEditor, extensions, files | workspace, mergeEditor, extensions |
| replNotebook | 1,616 | notebook, interactive, 4 more | interactive |
| searchEditor | 2,836 | search | search |
| snippets | 2,669 | | comments, codeEditor, interactive, notebook |
| timeline | 2,389 | files, multiDiffEditor | localHistory, api |
| update | 523 | | extensions |
| webviewPanel | 1,216 | webview | webview, mediaPreview, customEditor, api |
| workspace | 2,572 | debug, extensions, preferences | scm |

## The core: many features stand on these

| feature | lines | features it needs | features that use it |
|---|---|---|---|
| accessibility | 2,919 | 3 | 18 |
| codeEditor | 8,353 | 4 | 15, api |
| debug | 34,725 | 9 | 7, api |
| extensions | 22,572 | 8 | 10, api |
| files | 14,467 | 0 | 14, api |
| notebook | 67,624 | 14 | at least 9, api |
| scm | 16,166 | 4 | 4, api |
| search | 15,297 | 7 | 3, api |
| tasks | 16,348 | 2 | 2, api |
| terminal | 25,881 | 3 | 8, api |
| terminalContrib | 17,632 | 5 | terminal, api |
| testing | 21,577 | 5 | debug, api |
| webview | 4,130 | 3 | 8, api |

The strongest knots: notebook, interactive and replNotebook work as one feature; terminal and terminalContrib import each
other more than 140 times; search and notebook share 28 imports. Untangling them is a redesign, not a cleanup.
