# IPC: how the window and the main process talk

**What it is.** The workbench speaks VS Code's own binary message format. Three pieces of ours carry it:

- `crates/vscode-ipc/` (about 940 lines): the format in Rust, plus `ChannelServer`, which routes a call to a service.
- `preload/preload.js` (202 lines): gives the page `window.vscode` and forwards bytes to Rust.
- `src-tauri/src/services/message_port.rs` (503 lines) and `src/vs/base/parts/ipc/node/ipc.tenacityPort.ts`: a
  "port" is a Unix socket between a window or Rust and a Node process, with length-prefixed messages.

**Is the shape right?** Yes. The format has to match `src/vs/base/parts/ipc/common/ipc.ts`, and the crate is a close,
short port of it. The preload has nothing to remove except the items in [boundaries.md](boundaries.md).

**Recursion here is right, don't "fix" it.** `Value::encode`, `decode`, `from_json` and `into_json`
(`crates/vscode-ipc/src/value.rs:67-160`) call themselves for lists inside lists. The data is a tree, real messages
nest two or three levels, and `decode` refuses more than 64 levels (`value.rs:61`, `:143`). A loop would need its own
stack and more code.

All findings are in our own code.

### IPC-1: Every reply is copied once before it is sent

`crates/vscode-ipc/src/message.rs:47`, `:82-95`, `:114-129` · ours · about 0 lines, 5 copies gone · risk: low

- **Now:** `encode(&self)` borrows the message but `frame` wants to own the body, so each branch does `data.clone()`
  or `arg.clone()`. Reading a 20 MB file copies 20 MB, then writes it into the output buffer, then drops the copy.
- **Why it is too much:** no caller in the program uses the message again after encoding it
  (`server.rs:104`, `:121`, `:191`, `:210`, `src-tauri/src/services/pty_host.rs:231`).
- **Simpler:** `pub fn encode(self)`. The five `.clone()` calls on bodies and four on names go away.
- **Callers and risk:** `pty_host.rs` passes `&Request`; pass it by value there. The round-trip tests in `message.rs`
  (lines 170, 184, 191) compare after encoding, so they need `r.clone().encode()`.
- **Check:** `cargo test --workspace`.

### IPC-2: There are two clients for the same protocol

`crates/vscode-ipc/src/server.rs:68-70`, `:95-118` and `src-tauri/src/services/pty_host.rs:155-323` · ours ·
about -50 lines · risk: medium

- **Now:** `ChannelServer::call` can call a channel on the other side (one user: links, `url.rs:166`). `pty_host.rs` has
  its own `Client` that does the same and adds events, cancelling and a queue for messages sent too early.
- **Why it is too much:** both number their requests, keep a map of waiting calls and turn the same three reply kinds
  into a `Result` (`server.rs:108-118` and `pty_host.rs:213-227`).
- **Simpler:** move `Client` into the crate, built from "a function that sends bytes". `ChannelServer` holds one and
  hands it messages 201 to 204. `pty_host.rs` keeps only starting and restarting the process.
- **Callers and risk:** `url.rs` and every terminal call. Do it together with [BOUND-1](boundaries.md), which removes
  the early-message queue.
- **Check:** `cargo test --workspace`, then open a terminal, run a command and close it.

### IPC-3: A test that checks nothing

`crates/vscode-ipc/src/server.rs:241`, `:389-401` · ours · -4 lines · risk: low

- **Now:** `dropping_the_server_ends_never_resolving_calls` calls a command named `"hang"`. The test service has no such
  command (it knows `echo`, `ctx` and `slow`, line 249), so the call fails at once. The list `HANGING` that should
  hold the waiting calls is never filled, so the final loop runs zero times.
- **Why it matters:** the test passes even if the code it names is broken. This is a gap, not only extra code.
- **Simpler:** call `"slow"`, take the task's abort handle from `server.active` before the drop, and wait for
  `is_finished()` after it. Delete `HANGING`.
- **Check:** remove the `abort()` in `Drop` (`server.rs:227`) for a moment: the test must fail.

### IPC-4: Up to four threads and a polling loop per port

`src-tauri/src/services/message_port.rs:99-148`, `:214-230`, `:252-262` · ours · about -40 lines · risk: medium

- **Now:** each port starts a thread that asks "has anyone connected?" every 20 ms, a reader thread, a forwarding
  thread, and a thread that sleeps 60 seconds to drop a port nobody claimed.
- **Why it is too much:** tokio (the async library already used here) has sockets and timers. A task is cheaper than a
  thread, accepting needs no polling, and closing is "drop the task" instead of a flag plus a dropped sender plus a
  socket shutdown.
- **Simpler, in two steps.** Step one is safe alone: replace the 60-second thread with
  `tauri::async_runtime::spawn` and `tokio::time::sleep` (same size, one thread less per port). Step two: rewrite
  `open` with `tokio::net::UnixListener` (needs tokio's `net` and `io-util` features).
- **Callers and risk:** extension host, shared process and every window depend on this file. Keep the private folder
  mode, the path length limit, the 256 MB frame limit and "a port is claimed once": those are checks on input.
- **Check:** `cargo test -p tenacity message_port`; it covers order, close, stale sockets and limits.

### IPC-5: Cleanup for a socket name no release ever used

`src-tauri/src/services/message_port.rs:82-86` · ours · about -7 lines with its test part · risk: low

- **Now:** `remove_stale` also deletes files named with 12 hex digits, an "old format".
- **Why it is too much:** only development builds of this unpublished program ever made such files.
- **Simpler:** delete the branch and the `old` file in the test (`:371`).
- **Check:** `cargo test -p tenacity message_port`.

### IPC-6: Zero does not need its own case

`crates/vscode-ipc/src/value.rs:170-183` · ours · -7 lines · risk: low

- **Now:** `write_vql` (a number written in 7-bit groups) returns early for 0, then loops for the rest.
- **Simpler:**
  ```rust
  while value > 0x7f {
      out.push(value as u8 | 0x80);
      value >>= 7;
  }
  out.push(value as u8);
  ```
- **Check:** `cargo test -p vscode-ipc`.
