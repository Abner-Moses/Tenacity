# Security audit leads not yet checked (2026-12-06)

These come from the coverage critic of the Cloudflare `security-audit` skill run. The run was stopped for the usage limit. Each lead is an area that no audit unit has checked yet. They are not confirmed findings.

1. **Lifecycle veto tokens** (`ipc.rs` `vscode_send`, `lifecycle.rs` resolve/parse_reply).
   - `vscode_send` doesn't know which window sent a message.
   - The `vscode:ok|cancel|reply<token>` tokens are small integers.
   - So any page could resolve or cancel another window's unsaved-changes veto.
   - Also check that `reset()` on reload doesn't leave stale tokens, and that the eprintln of unported channels can't flood the log.
2. **Tauri capability surface** (`capabilities/workbench.json`, `withGlobalTauri: true`).
   - List every `core:default` command and every `plugin:dialog|*` command a page can call without going through ChannelServer (event emit/listen, menu, window and webview commands on other windows' labels).
3. **Menubar ids** (`menubar.rs` on_click, OPEN_PREFIX, FILE_PREFIX).
   - The renderer supplies the paths and labels inside menu ids, and on_click passes them to `open_in` without validation.
   - Check whether an id can be forged to collide with `tenacity.quit`.
   - The menu spec has no size limit.
4. **keyboard_layout.rs unsafe FFI.**
   - Null returns from the TIS functions.
   - UCKeyTranslate buffer length.
   - CFRelease ownership.
   - Main-thread requirement.
   - A panic inside an unsafe block.
5. **window_config / fetchShellEnv.**
   - Both send the full login-shell environment and the machineId to the page.
   - The Backups and logs directories are created from folder-derived ids: check their file modes and whether ids can collide.
6. **workspaces.rs / profiles.rs.**
   - Recent-URI parse and dedupe.
   - No limit on the size of the recents list.
   - Profile arguments that may end up in paths.
7. **nativeHost breadth.**
   - `moveItemToTrash` of any path.
   - `relaunch` argv.
   - Blocking dialogs can stack.
   - The `findFreePort` loop has no bound.
   - pbcopy/pbpaste output has no size limit.
8. **ipc.tenacityPort.ts.**
   - No maximum frame size: a 4 GiB length prefix makes it buffer without limit.
   - Port paths from JSON are connected without a check that they lie under the 0700 directory.
   - The env var is inherited by child processes.
9. **files.rs / pty_host.rs write side.**
   - writeFile following symlinks.
   - Recursive delete/copy depth.
   - Watcher count.
   - pty spawn count and fd cleanup.
   - unwrap on renderer data.
