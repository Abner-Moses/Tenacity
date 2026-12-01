# Rust IPC channels (main process)

Each file in this folder is one VS Code main-process IPC channel, ported from a TypeScript
`electron-main` service. The TypeScript workbench talks to it unchanged. Keep the channel name,
command names, argument shapes, return shapes and error names exactly as upstream.

Read `mod.rs`, `logger.rs` and `native_host.rs` before you write a channel.

## Channels that exist

| channel | file | upstream TS source | status |
|---|---|---|---|
| `logger` | `services/logger.rs` | `src/vs/platform/log/electron-main` + `src/vs/platform/log/common/logIpc.ts` | done |
| `storage` | `services/storage.rs` | `src/vs/platform/storage/electron-main/storageIpc.ts` | done. Runs on the main thread (W25) |
| `localFilesystem` | `services/files.rs` | `src/vs/platform/files/node/diskFileSystemProviderServer.ts` | done. `watch`/`unwatch` exist but nothing calls them until the watcher is routed here (W26) |
| `nativeHost` | `services/native_host.rs` | `src/vs/platform/native/electron-main/nativeHostMainService.ts` | partial. Dialogs not ported (W29) |

Two named channels are not `ServerChannel`s. They are handled in `src-tauri/src/ipc.rs`, in
`vscode_invoke`:

- `vscode:windowConfig` → `src-tauri/src/window_config.rs`
- `vscode:fetchShellEnv` → `src-tauri/src/shell_env.rs`

## Channels to port next (in this order)

| channel | upstream TS source | notes |
|---|---|---|
| `userDataProfiles` | `src/vs/platform/userDataProfile/electron-main` | default profile only. Events, create and remove |
| `workspaces` | `src/vs/platform/workspaces/electron-main` | recents (`getRecentlyOpened`) |
| `keyboardLayout` | `src/vs/platform/keyboardLayout/electron-main` | macOS TIS |
| `menubar` | `src/vs/platform/menubar/electron-main` | build a Tauri native menu |
| `url` | `src/vs/platform/url/electron-main` | `tenacity://` deep links |
| `launch` | `src/vs/platform/launch/electron-main` | `tenacity` CLI to running instance |
| `encryption` | `src/vs/platform/encryption/electron-main` | macOS Keychain (`keyring` crate) |
| `extensionHostStarter` | `src/vs/platform/extensions/electron-main/extensionHostStarter.ts` | spawns the Node ext host |
| `localPty` | `src/vs/platform/terminal/electron-main` | proxies to the Node pty host |
| `webview` | `src/vs/platform/webview/electron-main` | find-in-page and loopback origin |
| `externalTerminal` | `src/vs/platform/externalTerminal/electron-main` | opens Terminal.app |
| `extensionhostdebugservice` | `src/vs/platform/debug/electron-main` | extension debugging |
| `update` | `src/vs/platform/update/electron-main` | foundation only (`tauri-plugin-updater`) |

Paths come from `docs/ARCHITECTURE.md`. If that file changes, follow it.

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
  `tauri::async_runtime::spawn_blocking`. See `native_host.rs`.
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
- **One window, id 1, for now (W24).** `native_host.rs` and `ipc.rs` hard-code it. Route by
  window id when multi-window lands (step 6).

## How to check a channel in the real app

Run the tracer from `CLAUDE.md` ("Continuing step 5"):

```bash
pnpm run compile                                   # after any change under src/
cargo build -p tenacity
./target/debug/tenacity /path/to/some/folder 2> /tmp/tenacity.log &   # opens that folder
sleep 15; pkill -f target/debug/tenacity
grep -v "^vscode-file" /tmp/tenacity.log | head -40
```

Read the log:

- `NotImplemented ... '<channel>.<method>' is not implemented yet` (from `CallError::not_implemented`):
  the workbench called a method you have not ported. Port that method next. Port only what the
  tracer shows.
- `[renderer] ...`: the workbench's console errors. These print in debug builds only (W28).
  The first one is usually the real problem.
- `ignoring IPC message on unported channel 'vscode:...'`: the window sent a named channel that
  is not handled. Port it if the workbench needs it.
- To see the window, open Safari, then Develop, then this Mac, then Tenacity. That opens the Web
  Inspector.
