# Main process: startup, windows, quit

**What it is.** The Rust program itself: it opens windows, keeps one instance running, serves the app's files to the
window (`vscode-file://`), serves webview pages from a small local web server, and asks each window before closing.
Files: `src-tauri/src/{lib,launch,ipc,window_config,protocol,shell_env,webview_server}.rs` and
`src-tauri/src/services/{lifecycle,open_files,url}.rs`, about 2,500 lines. Entry point: `run()` in `lib.rs`.

**Is the shape right?** Yes. One file per job, no layers, no traits with one implementation. Leave these alone:

- `css_modules` (`src-tauri/src/window_config.rs:340`) already walks folders with a loop and a list, not recursion.
- `launch.rs`, `protocol.rs` and `webview_server.rs` are small and mostly checks on untrusted input. The `vscode-coi`
  headers (`src-tauri/src/webview_server.rs:98`) look unused but are not: `webviewElement.ts:487` sends that parameter.
- The Objective-C code in `lib.rs` (`ignore_saved_windows`, `dock_quit`) has no shorter form.

All findings are in our own code.

### MAIN-1: One loop per URL instead of a shared queue with a "flushing" flag

`src-tauri/src/services/url.rs:28-99` · ours · about -45 lines with tests · risk: medium

- **Now:** `tenacity://` links go into a queue of (URL, tries). `drain` empties it with two nested loops, a flag that
  says "someone is already draining", a list of unhandled URLs pushed back in reverse, and a last check for a URL that
  slipped in between.
- **Why it is too much:** the queue exists to retry a URL up to 10 times, 500 ms apart. Every hard part (flag, push
  back, last check) comes from sharing one queue between URLs that have nothing to do with each other.
- **Simpler:** one task per URL.
  ```rust
  async fn deliver(url: Url, call: impl AsyncFn(Url) -> bool, retries: u32, delay: Duration) {
      for _ in 0..=retries {
          if call(url.clone()).await { return; }
          tokio::time::sleep(delay).await;
      }
      eprintln!("Tenacity: giving up on {url} after {retries} retries");
  }
  ```
  The only state left is a plain list of URLs that arrived before the first window connected.
- **Callers and risk:** `flush` is called from `vscode_hello` (`src-tauri/src/ipc.rs:234`). Two links opened at the same
  moment could reach the workbench in either order; today they keep their order. The user confirms each link, so order
  does not matter much. Keep the confirmation step and the URL checks exactly as they are.
- **Check:** `cargo test -p tenacity url`, then `open "tenacity://file/<path>"` with the app closed and with it open.

### MAIN-2: `vscode_hello` takes eight arguments it can look up itself

`src-tauri/src/ipc.rs:184-187` · ours · about -3 lines, one lint exception gone · risk: low

- **Now:** six services come in as `State` arguments, with `#[allow(clippy::too_many_arguments)]` and a comment that
  says the number is fixed by the services.
- **Why it is too much:** it is not fixed. The same function already uses `window.state::<...>()` for two other
  services (lines 193 and 226).
- **Simpler:** keep `window` and `on_message`; read every service with `window.state()`.
- **Callers and risk:** called only by the preload, with `onMessage` only (`preload/preload.js:65`), so nothing changes
  for it.
- **Check:** `cargo clippy`, then start the app.

### MAIN-3: "Is this a workspace file?" is written five times

`src-tauri/src/window_config.rs:214`, `:305`, `:313`, `src-tauri/src/services/open_files.rs:20`,
`src-tauri/src/services/url.rs:112` · ours · about -6 lines · risk: low

- **Now:** each place repeats `path.extension().is_some_and(|e| e == "code-workspace")`. `recent` and `workspace`
  (`window_config.rs:304-317`) also build the same `{ id, configPath }` object.
- **Why it is too much:** one fact in five places.
- **Simpler:** `pub fn is_workspace_file(path: &Path) -> bool`, and `recent` uses `workspace(path)` for its first case.
- **Callers and risk:** none outside these files. `parse_args` also asks `is_file()`; keep that part there.
- **Check:** `cargo test -p tenacity window_config open_files url`.

### MAIN-4: Windows and "other Unix" branches in a macOS-only program

`src-tauri/src/shell_env.rs:18`, `src-tauri/src/window_config.rs:349`, `:359` · ours · about -4 lines · risk: low

- **Now:** a `cfg!(windows)` test, a backslash replacement and a `#[cfg(unix)]` guard with an empty fallback.
- **Why it is too much:** the project does not write Windows paths for now (`CLAUDE.md`, "Platform focus"), and
  `lib.rs` would not build on Windows anyway.
- **Simpler:** delete the three. If Windows starts, the compiler and the `shortcut: macOS only` comments show the spots.
- **Check:** `cargo test -p tenacity`.

### Not worth changing

`Lifecycle` (`src-tauri/src/services/lifecycle.rs:26-38`) keeps five small locked fields with a documented order. One
`Mutex<State>` would read better, but it saves no lines and this code guards unsaved files. Leave it until it needs a
real change.
