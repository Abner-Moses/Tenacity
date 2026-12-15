# Doc changes from the lifecycle fixer group

## docs/WORKAROUNDS.md

Replace the W27 row with:
| W27 | logger events | Upstream main keeps a cross-window logger registry and fires change events | `setLogLevel`/`setVisibility`/`registerLogger`/`deregisterLogger` do nothing in main; `onDidChangeLoggers/LogLevel/Visibility` are valid streams that never fire, so a log level or visibility change applies only to the window that made it (multiple windows exist since 3.10). Port the registry if that matters. Storage broadcast: W52 | `src-tauri/src/services/logger.rs` | open |

Add a row after W52 (next free number, W53 (assigned)):
| W53 | menubar | Upstream opens a window when a menu item is clicked with no window open and runs the item there | With no window (macOS, W51), any workbench menu item opens an empty window; Open Recent folders/workspaces open in it, but other items (Open Folder, Open Recent files, commands) are not replayed: there is no queue for events sent before a new workbench connects. Click again in the new window | `src-tauri/src/services/menubar.rs` | partial |
