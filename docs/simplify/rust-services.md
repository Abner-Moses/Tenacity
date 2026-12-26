# Rust services: what the workbench asks the main process to do

**What it is.** Each service is a named channel the workbench calls: files, storage, dialogs and clipboard
(`nativeHost`), menus, recent files, keychain, updates, keyboard layout, external terminal, logs. They replace
upstream's Electron main-process services and keep the same names and argument shapes. Files:
`src-tauri/src/services/*.rs` except the process ones ([node-processes.md](node-processes.md)) and
`lifecycle`, `url`, `open_files` ([main-process.md](main-process.md)); about 3,900 lines. They are registered in
`vscode_hello` (`src-tauri/src/ipc.rs:187`).

**Is the shape right?** Yes: one file per channel, one `match` per file. `keyboard_layout.rs`, `logger.rs`,
`profiles.rs`, `webview.rs` and the crypto in `encryption.rs` need nothing. What repeats is the glue around the
`match`. The long lists of commands that return a fixed answer are correct: the workbench calls them
([BOUND-3](boundaries.md) has the few it does not).

All findings are in our own code.

### RUST-1: Deleting many files at once makes the watcher check every pair

`src-tauri/src/services/files.rs:443-453` · ours · -7 lines · risk: low

- **Now:** after a burst of file events, `coalesce` drops deletes that lie under a deleted folder. It compares every
  deleted path with every kept path (`kept.iter().any`), then looks each one up again in the same list
  (`kept.contains`).
- **Why it matters:** the work grows with the square of the number of deletes. Measured with the two versions side by
  side: 8,000 files deleted in one folder (a branch switch does this) take 2.6 seconds, the version below 4.5
  milliseconds.
- **Simpler:** sorted paths put everything inside a folder right behind it.
  ```rust
  let mut kept: Vec<PathBuf> = out.iter().filter(|(_, k)| *k == 2).map(|(p, _)| p.clone()).collect();
  kept.sort();
  kept.dedup_by(|p, folder| p.starts_with(&*folder));
  out.retain(|(p, k)| *k != 2 || kept.binary_search(p).is_ok());
  ```
- **Callers and risk:** one caller, `watch`. Both versions gave the same result on 20,000 random inputs.
- **Check:** `cargo test -p tenacity coalesce`; add one line to that test with a folder, a file inside it and a sibling
  whose name starts the same (`a`, `a/x`, `a-b`).

### RUST-2: One storage service per window, held together by two global variables

`src-tauri/src/services/storage.rs:23-31`, `:73`, `:101-129`; created in `src-tauri/src/ipc.rs:202` and
`src-tauri/src/services/shared_process.rs:288` · ours · about -15 lines · risk: medium

- **Now:** each window and the shared process get their own `Channel` with their own database connections. Because all
  windows write the same files and must hear about each other's changes, a global lock (`COMMIT_ORDER`) puts all writes
  in one order and a global list (`LISTENERS`) holds everyone's subscriptions.
- **Why it is too much:** with the global lock, only one of the connections works at a time anyway. The separate copies
  give nothing.
- **Simpler:** one `Arc<Channel>` kept by Tauri (`.manage`), like `pty_host::Channel`. `LISTENERS` becomes a field, the
  lock on `open` does the ordering, `COMMIT_ORDER` goes. The `workspaces` service on top can then be one per app too,
  and its "recent list changed" event reaches every window (today only its own, `docs/WORKAROUNDS.md` W35).
- **Callers and risk:** workspace databases would stay open after their window closes; close them when the window goes.
  `isUsed` (`:65-69`) then sees all windows' databases, which is what upstream answers.
- **Check:** `cargo test -p tenacity storage workspaces`, then two windows: a theme change in one shows in the other.

### RUST-3: The paste command talks to macOS by hand

`src-tauri/src/services/native_host.rs:738-757` · ours · about -13 lines · risk: low

- **Now:** 17 lines declare Apple's low-level functions and cast function pointers. The comment says this avoids a
  direct dependency on `objc2`.
- **Why it is too much:** `objc2` is a direct dependency now (`src-tauri/Cargo.toml:39`) and `lib.rs:266-326` uses it.
- **Simpler:**
  ```rust
  let app: *mut AnyObject = msg_send![class!(NSApplication), sharedApplication];
  let _: bool = msg_send![app, sendAction: sel!(paste:), to: null, from: null];
  ```
- **Callers and risk:** `triggerPaste`, used by the editor's and terminal's paste. Still main thread only.
- **Check:** right-click > Paste in an editor and in a terminal.

### RUST-4: Two functions remove the `&&` from labels

`src-tauri/src/services/menubar.rs:219`, `src-tauri/src/services/native_host.rs:594` · ours · about -18 lines · risk: low

- **Now:** labels mark their shortcut letter as `&&File` or `文件(&&F)`. Two hand-written loops strip that.
- **Why it is too much:** same rule twice. They differ only for a non-ASCII letter in the brackets: the menu one
  removes `(&&О)` with a Cyrillic letter, the dialog one keeps it.
- **Simpler:** keep the one in `menubar.rs`, make it `pub(super)`, call it from `native_host.rs`, keep both tests.
- **Check:** `cargo test -p tenacity menubar native_host`.

### RUST-5: The recent list removes duplicates twice

`src-tauri/src/services/workspaces.rs:150-189` · ours · about -8 lines · risk: low

- **Now:** a first loop drops unwanted entries (untitled workspaces, git's scratch files) and duplicates, with a
  closure and three comparisons. A second loop merges new and stored entries and drops duplicates again by location.
- **Why it is too much:** the second loop alone already handles duplicates inside the new entries.
- **Simpler:** turn the first loop into `incoming.into_iter().filter(|e| wanted(e, untitled_home))`.
- **Callers and risk:** duplicates in one call now also pass on a missing label, which is what the merge does for all
  others.
- **Check:** `cargo test -p tenacity recents`.

### RUST-6: "Run this off the main thread" is written out six times

`files.rs:554`, `native_host.rs:680`, `workspaces.rs:115`, `external_terminal.rs:153`, `encryption.rs:99-111` (all in
`src-tauri/src/services/`) · ours · about -20 lines · risk: low

- **Now:** each service repeats: start a blocking task, wait, turn a crash into a `CallError`, turn `null` into
  "undefined". `encryption.rs` also puts each action in a boxed closure.
- **Simpler:** one function in `services/mod.rs`:
  ```rust
  pub async fn blocking<T: Send + 'static>(f: impl FnOnce() -> Result<T, CallError> + Send + 'static) -> Result<T, CallError> {
      tauri::async_runtime::spawn_blocking(f).await.map_err(|e| CallError::message(e.to_string()))?
  }
  ```
  In `encryption.rs` the whole `match` runs inside it.
- **Check:** `cargo test -p tenacity`.

### RUST-7: Subscriber lists are written by hand in six services

`native_host.rs:51`, `workspaces.rs:41`, `storage.rs:111`, `extension_host_debug.rs:18`, `extension_host_starter.rs:29`,
`pty_host.rs:328` (all in `src-tauri/src/services/`) · ours · about -20 lines · risk: low

- **Now:** each keeps a locked list of senders, adds one in `listen`, and on `fire` drops the dead ones.
- **Why it is too much:** the same two functions six times. `extension_host_debug.rs:50-51` even needs a comment about
  when its own version cleans up.
- **Simpler:** an `Emitter` in `services/mod.rs` with `listen() -> EventStream` and `fire(Value)`. Storage and the
  extension host keep their filter (window, id) as a map key.
- **Check:** `cargo test -p tenacity`.

### RUST-8: Copies of small things

ours · about -25 lines together · risk: low

- **Default written again:** `listen` in `menubar.rs:284-286`, `external_terminal.rs:161-163` and
  `encryption.rs:121-123` only returns "Event not found", which `ServerChannel::listen` already does
  (`crates/vscode-ipc/src/server.rs:56`). Delete the three.
- **Address to text:** `storage.rs:217` (`uri_string`) is a shorter `workspaces.rs:246` (`uri_to_string`). Keep the
  second. The text must stay identical: it is stored in `workspace.json`.
- **The open-files event:** `menubar.rs:91` builds it by hand; `native_host.rs:539` (`ipaths_event`) exists.
- **File type:** `files.rs:137` builds a whole JSON answer to read one number back out of it. Let `stat` use a
  `file_type(&Metadata)` function instead.

Check: `cargo test -p tenacity`.

### RUST-9: The "extension development window" relay has nobody at the other end

`src-tauri/src/services/extension_host_debug.rs:13-54` · ours · about -35 lines with its test · risk: low

- **Now:** passes close, reload, terminate and attach messages between windows.
- **Why it is too much:** they only matter between a window that debugs an extension and the window it runs in. That
  second window can't open: `openExtensionDevelopmentHostWindow` answers `success: false` (line 40).
- **Simpler:** keep the channel, the failure answer and a silent `listen`; drop the list and `fire`. Bring the relay back
  together with the window (`docs/WORKAROUNDS.md` W65 calls this "partial").
- **Check:** starting an "Extension Host" debug session still shows the same error.

### Smaller, only when you are in the file anyway

- `src-tauri/src/services/update.rs:30-32`, `:174-188`: state in a lock plus an event stream that must handle "you
  missed some". `tokio::sync::watch` holds the latest value and sends changes; about -10 lines. It may skip a state that
  is replaced at once, which the update button does not mind. The whole feature is switched off until there is an
  update address, so this can wait.
- `src-tauri/src/services/storage.rs:132-141`: an error type with two cases, used by one function.

### Bugs seen on the way (not fixed)

- `src-tauri/src/services/external_terminal.rs:14`: the window title is still "VS Code Console".
- `src-tauri/src/services/native_host.rs:438`: the first line of the comment on `relaunch` describes
  `shell_command_target`, further down.
