# Doc changes for group "core" (branch claude/fix-core)

## docs/WORKAROUNDS.md: add rows

| W-core-1 | Navigation guard | Electron `will-navigate` + `setWindowOpenHandler` (app.ts:544,552) | `WebviewWindowBuilder::on_navigation` allows only `vscode-file:` URLs; `on_new_window` denies every `window.open`. Limit: wry gives no frame info, so iframes are filtered too; allow the `vscode-webview` origin when webviews arrive | `src-tauri/src/lib.rs` (`open_window`) | done |
| W-core-2 | Dock Quit / logout / AppleScript quit | `applicationShouldTerminate:` (Electron has it, tao 0.38 does not) | `dock_quit::install` adds the method to tao's `TaoAppDelegateParent` with the ObjC runtime: it cancels the terminate and calls `app.exit(0)`, so the quit goes through `ExitRequested` and the unsaved-changes veto like Cmd+Q. Not verified by hand yet (owner check: dirty file, Dock > Quit). Limit: it always cancels the terminate, so on logout/restart/shutdown macOS aborts the logout and the user must log out again after Tenacity quits; upgrade with NSTerminateLater + `replyToApplicationShouldTerminate:` from lifecycle's allow-exit path. Drop it if tao adds the callback (install prints a line then) | `src-tauri/src/lib.rs` (`dock_quit`), `objc2` dependency | done, needs hand check |

## Notes

- `boot_info` uses `env::vars_os` (lossy), so a non-UTF-8 environment variable no longer panics at window open.
- `Main::profile()` (window_config.rs) is the one place the default profile JSON is built; `vscode_hello` no longer builds the whole window config.
- `platform` in `boot_info` is hard-coded `darwin`; `windows_subsystem`, `mobile_entry_point` and the `staticlib`/`cdylib` crate types were removed.
