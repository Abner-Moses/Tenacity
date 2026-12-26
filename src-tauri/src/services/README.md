# Rust IPC channels (main process)

Each file in this folder is one VS Code main-process IPC channel, ported from a TypeScript
`electron-main` service. The TypeScript workbench talks to it unchanged. Keep the channel name,
command names, argument shapes, return shapes and error names exactly as upstream.

Read `mod.rs`, `logger.rs` and `native_host.rs` before you write a channel.

## Channels that exist

All of them are ported. The `electron-main` sources were deleted on 2026-12-26: read them in the initial commit
(`git show 9e39aa22:<path>`).

| channel | file | upstream TS source | notes |
|---|---|---|---|
| `logger` | `services/logger.rs` | `src/vs/platform/log/electron-main` + `src/vs/platform/log/common/logIpc.ts` |  |
| `storage` | `services/storage.rs` | `src/vs/platform/storage/electron-main/storageIpc.ts` | runs on the main thread (W25) |
| `localFilesystem` | `services/files.rs`, `files/watcher.rs` | `src/vs/platform/files/node/diskFileSystemProviderServer.ts` | the watcher is `files/watcher.rs` (W26) |
| `nativeHost` | `services/native_host.rs`, `native_host/` | `src/vs/platform/native/electron-main/nativeHostMainService.ts` | only the methods kept features call (W29); `native_host/` has one file per larger feature |
| `userDataProfiles` | `services/profiles.rs` | `src/vs/platform/userDataProfile/electron-main` | default profile only |
| `workspaces` | `services/workspaces.rs` | `src/vs/platform/workspaces/electron-main` | recents, untitled workspaces |
| `keyboardLayout` | `services/keyboard_layout.rs` | `src/vs/platform/keyboardLayout/electron-main` | macOS TIS |
| `menubar` | `services/menubar.rs` | `src/vs/platform/menubar/electron-main` | native macOS menu |
| `url` | `services/url.rs` | `src/vs/platform/url/electron-main` | `tenacity://` links |
| `encryption` | `services/encryption.rs` | `src/vs/platform/encryption/electron-main` | macOS Keychain (W69) |
| `extensionHostStarter` | `services/extension_host_starter.rs` | `src/vs/platform/extensions/electron-main/extensionHostStarter.ts` | Node extension host (W63) |
| `localPty` | `services/pty_host.rs` | `src/vs/platform/terminal/electron-main` | proxies to the Node pty host (W48) |
| `webview` | `services/webview.rs` | `src/vs/platform/webview/electron-main` | no-op (W67); pages come from `webview_server.rs` |
| `externalTerminal` | `services/external_terminal.rs` | `src/vs/platform/externalTerminal/electron-main` | Terminal.app (W65) |
| `extensionhostdebugservice` | `services/extension_host_debug.rs` | `src/vs/platform/debug/electron-main` | extension debugging (W65) |
| `update` | `services/update.rs` | `src/vs/platform/update/electron-main` | `tauri-plugin-updater` (W68) |

Two named channels are not `ServerChannel`s. They are handled in `src-tauri/src/ipc.rs`, in
`vscode_invoke`:

- `vscode:windowConfig` → `src-tauri/src/window_config.rs`
- `vscode:fetchShellEnv` → `src-tauri/src/shell_env.rs`

The `tenacity` command (upstream's `launch` channel) is a Unix socket in `src-tauri/src/launch.rs`.

## How to add a channel (step by step)

1. Read the upstream TypeScript **client**, not only the server. Find it with
   `grep -rn "getChannel('<name>')" src/vs`. The client decides what is called.
2. Write down, for each command: its name, the argument array shape, the return shape. For each
   event the client `listen`s to, write its name. Event names must match exactly.
3. Create `src-tauri/src/services/<name>.rs`. Add `pub struct Channel` and
   `impl vscode_ipc::ServerChannel for Channel` with `call` and `listen`. Copy `logger.rs` (the
   smallest) or `native_host.rs` (events, and work moved off the main thread).
4. Add `pub mod <name>;` to `src-tauri/src/services/mod.rs`.
5. Register it in `src-tauri/src/ipc.rs`, in `vscode_hello`, with the exact upstream channel name:
   `server.register("<name>", Arc::new(...));`.
6. For any command you have not ported, return `CallError::not_implemented(channel, command)`.
   Never return fake success. Never return an empty value to hide a gap.
7. Add a unit test for any non-trivial logic. Run `cargo test --workspace`. It must pass.
8. For any deliberate difference from upstream, add a comment
   `// shortcut: <the limit>, <when to upgrade>` at the code. Add a row to `docs/WORKAROUNDS.md`.
9. Commit as `main: port <name> channel`. In the same commit, update `docs/PLAN.md`,
   `docs/WORKAROUNDS.md` and the "Current state" section of `CLAUDE.md`.

## Things that bite

- **Window id is args[0].** A ProxyChannel client with a `context` (like `nativeHost`) sends
  `[windowId, ...args]`. Method arguments start at index 1. The `logger` and `storage` clients do
  not do this.
- **`vscode_message` runs on the main thread.** Tauri runs a plain `fn` command there. Blocking
  work, or Tauri window getters (they wait for the main thread), must go through
  `blocking` in `mod.rs`.
- **Keep upstream error names.** File-system errors use `<code> (FileSystemError)`, for example
  `EntryNotFound (FileSystemError)`. The workbench reads the code from the name. Use
  `CallError::new(name, message)` when the name matters.
- **Buffers are `Value::VSBuffer` (or `Value::Buffer`), not JSON.** `Value::into_json` turns bytes
  into a number array. Use the variant when the bytes matter.
- **Integers are 32-bit.** Use `Value::Int` for `i32`. A JSON number outside `i32` becomes
  `Value::Object`, and non-integer numbers do too.
- **Return `Value::Undefined` for TS `undefined` or `void`.** In `native_host.rs`, a JSON `null`
  is turned into `Undefined` for the same reason.
- **Events are `EventStream`s.** A stream may never fire, and that is fine (`futures::stream::pending()`).
  Dropping the stream unsubscribes. A `listen` for an unknown channel or event gets no reply; the
  only trace is an `ipc: … can't listen to …` line on stderr. Check event names against the client.
- **Several windows.** Each window has its own `ChannelServer`; route by the window id or label, never assume id 1.

## How to check a channel in the real app

Start a debug build and read its log, as in [`docs/DEVELOPING.md`](../../../docs/DEVELOPING.md#debug). A `NotImplemented` line
names the next method to port. Port only what the log shows.
