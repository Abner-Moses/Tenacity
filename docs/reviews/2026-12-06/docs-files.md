# Doc changes for group "files" (branch claude/fix-files)

## docs/WORKAROUNDS.md
- Row for the localFilesystem channel (files.rs): add "Trash uses NSFileManager trashItemAtURL (trash crate DeleteMethod::NsFileManager), like Electron's shell.trashItem; no Finder sound or Apple Events permission. `rename` falls back to copy + delete across volumes (EXDEV), keeping symlinks (upstream resolves them). `read` lengths are clamped to the remaining file size and 64 MiB."
- Add a note to the files row: "readdir names are not NFC-normalized (upstream does on macOS, pfs.ts:179-186); NFD names on HFS+ volumes may not compare equal to NFC paths. Fix when a Unicode-normalization crate is added."
- W35: the code now carries the matching `shortcut:` comment in workspaces.rs (no text change needed). Workspaces SQLite reads/writes now run in spawn_blocking (off the main thread).

## Follow-up outside this group
- native_host.rs:385 (`moveItemToTrash`) still calls `trash::delete` (Finder/osascript). Apply the same 3 lines as files.rs "delete" (TrashContext + DeleteMethod::NsFileManager).

## Also done in this branch (no doc text needed)
- `stat`/unlock/write errors use the owner write bit only (mode & 0o200), like upstream.
- workspaces: a `Mutex<()>` serializes load -> modify -> save; `write` uses `checked_add`; file watcher uses `symlink_metadata` so dangling links are not DELETED.
- Windows/Linux `cfg` leftovers removed from files.rs.

## Senior review follow-ups
- `read` clamps to the remaining size only for regular files (FIFOs/devices report size 0); a metadata error is returned, not treated as 0.
- EXDEV fallback: a symlink moved over an existing file on another volume fails EEXIST (in the `shortcut:` comment).
- workspaces: concurrent un-awaited calls may apply out of order (Mutex not FIFO); `shortcut:` comment added.
