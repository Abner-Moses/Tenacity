# Doc updates for fix-storage (3.12)

## W52 row (docs/WORKAROUNDS.md), replace with
| W52 | storage | Upstream broadcasts `onDidChangeStorage` to all windows, debounced 100 ms, including the writer | Broadcast to the other windows only (application, profile and shared storage; workspace never, as upstream), per call, not debounced; the writer is not echoed, except after a successful `compareAndSwap` (it doesn't cache that value) | `src-tauri/src/services/storage.rs` | done |

## ROADMAP 3.12 (docs/ROADMAP.md), tick
- [x] 3.12 Broadcast onDidChangeStorage to the other windows (W52). Done 2026-12-15 (`claude/fix-storage`); owner check: two windows, change a setting-backed storage value in one (e.g. toggle the sidebar or open a view), the other sees it without reload.
