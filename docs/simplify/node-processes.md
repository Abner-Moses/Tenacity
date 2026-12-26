# Node processes: extension host, shared process, terminal host

**What it is.** Three kinds of Node program run next to the Rust process:

| Process | Runs | Started by (in `src-tauri/src/services/`) | Talks over |
|---|---|---|---|
| extension host, one per window | extensions | `extension_host_starter.rs` (441 lines) | Unix socket port |
| shared process, one per app | installing extensions, cleanup jobs | `shared_process.rs` (350) | Unix socket ports |
| pty host, one per app ("pty": the pipe behind a terminal) | shells | `pty_host.rs` (543) | Node's own IPC pipe, base64 text |

All three enter through `src/bootstrap-fork.ts`. TypeScript side: `src/vs/workbench/api/node/extensionHostProcess.ts`,
`src/vs/code/electron-utility/sharedProcess/`, `src/vs/platform/terminal/node/ptyHostMain.ts`.

**Is the shape right?** Mostly. Separate processes are right: a crash in an extension or a shell must not take the app
down. What is off is that the pty host uses its own transport ([BOUND-1](boundaries.md), the biggest item here).
`wait_exit` and the "exited" flag (`extension_host_starter.rs:91-96`, `:127-143`) look heavy but prevent killing a
stranger's process after a pid is reused. Keep them.

### NODE-1: Loader code for an Electron archive, and it can crash the app's helpers

`src/bootstrap-esm.ts:20-213`, `src/bootstrap-node.ts:61-127` · inherited · about -260 lines · risk: low

- **Now:** both files hook Node's module lookup so imports can be found in `node_modules.asar`, a single-file archive
  that Electron can read. The first one also maps `fs` to Electron's `original-fs`.
- **Why it is too much:** nothing builds an asar any more and plain Node can't read one.
- **It is also a bug.** The code switches itself on when the variable `ELECTRON_RUN_AS_NODE` is set. The extension host
  sets that variable for everything an extension starts (`src/vs/workbench/api/node/extensionHostProcess.ts:118`), and
  real VS Code does the same. If one of those programs starts Tenacity, our Node processes inherit it and the first
  `import 'fs'` fails with `No such built-in module: node:original-fs`. Confirmed by running the function alone in
  Node 24 with and without the variable. Rust does not remove the variable (`DANGEROUS_ENV`,
  `src-tauri/src/services/node.rs:6`).
- **Simpler:** delete both functions, their comments, their calls and the imports only they use.
- **Callers and risk:** no test covers them. `src/vs/base/common/network.ts`, `src/vs/amdX.ts` and
  `src/vs/base/node/ripgrep.ts` also mention asar paths; follow each one before deleting it.
- **Worth it although inherited?** Yes: it is a crash, and these files run first in every Node process.
- **Check:** `pnpm run test-node`, then `ELECTRON_RUN_AS_NODE=1` in front of the app's start command: the Extensions
  view and a terminal must work.

### NODE-2: The VS Code command line program, which we don't ship (deleted 2026-12-27)

`src/cli.ts`, `src/bootstrap-cli.ts`, `src/vs/code/node/cli.ts` (585 lines), `src/vs/code/node/cliArgs.ts`,
`src/vs/code/node/cliProcessMain.ts` (290), `src/vs/platform/environment/node/stdin.ts`, `wait.ts`,
`src/vs/platform/state/node/stateService.ts` (204), `state.ts`, `src/vs/platform/userDataProfile/node/userDataProfile.ts`,
`src/vs/base/node/terminalEncoding.ts`,
`src/bootstrap-node.ts:202-262` (`configurePortable`) · inherited · about -1,500 lines · risk: low

- **Now:** upstream's `code` command: installs extensions from the shell, waits for files to close, reads stdin.
- **Why it is too much:** our `tenacity` command is a shell script that starts the Rust program
  (`resources/darwin/bin/tenacity`), and Rust reads the arguments (`window_config.rs:207`). Nothing starts `cli.js`.
  The files only import each other.
- **Simpler:** delete them, their tests (`src/vs/code/test/node/cliArgs.test.ts`) and the entry
  `vs/code/node/cliProcessMain` in `build/next/index.ts:109`.
- **Owner decision needed:** this is the only implementation of `--install-extension`. Our command does not reach it
  today, so users lose nothing, but deleting it means giving that option up or writing it again. If it is wanted, the
  other way is to connect the script to `cliProcessMain.ts` and delete only `cli.ts` and its helpers.
- **Callers and risk:** `terminalEncoding.ts` is also used by one encoding test, and `src/vs/platform/state` has its own
  tests; delete those parts too.
- **Worth it although inherited?** Yes. Deleted files merge easily: upstream changes to them are just dropped.
- **Check:** `pnpm run typecheck-client`, `pnpm run test-node`.

### NODE-3: The "raw connection" to the shared process has no caller

`src-tauri/src/services/shared_process.rs:33-43`,
`src/vs/workbench/services/sharedProcess/electron-browser/sharedProcessService.ts:69`,
`src/vs/platform/sharedProcess/common/sharedProcess.ts:17`,
`src/vs/code/electron-utility/sharedProcess/sharedProcessMain.ts:117`, `:424-443` · inherited, our Rust half · about
-45 lines · risk: low

- **Now:** a window can ask for a normal connection or a "raw" one that skips the channel protocol.
- **Why it is too much:** nothing calls `createRawConnection()`, and nothing listens to `onDidWindowConnectRaw`.
- **Simpler:** delete the method, the constant, the filter in `sharedProcessMain.ts` and the second row of
  `CONNECTIONS`. `response_channel` becomes one comparison.
- **Callers and risk:** one test stub (`src/vs/workbench/test/electron-browser/workbenchTestServices.ts:59`) and the
  Rust test at `shared_process.rs:308`.
- **Check:** `pnpm run typecheck-client`, `cargo test -p tenacity shared_process`, then open the Extensions view.

### NODE-4: The same start-a-Node-process code three times

`pty_host.rs:82-125`, `shared_process.rs:201-231`, `extension_host_starter.rs:59-88` (all in `src-tauri/src/services/`) ·
ours · about -25 lines · risk: low

- **Now:** `forward` (print each output line of the child) is copied word for word except for the name in the prefix.
  The parent-pid variable, the removal of dangerous variables and the pipe setup are written three times.
- **Why it is too much:** a new dangerous variable or a new required setting must reach three places. `node.rs` already
  exists for this.
- **Simpler:** `node::command(app_root, entry_point) -> Command` and `node::log_output(name, &mut Child)`.
- **Callers and risk:** the extension host starts from an empty environment on purpose (`env_clear`) and reports its
  output as events. It should share only the variable names, not the logging.
- **Check:** `cargo test -p tenacity`.

### NODE-5: `start` takes seven arguments and `launch` nine

`src-tauri/src/services/extension_host_starter.rs:206-236`, `:284-285` · ours · about -12 lines · risk: low

- **Now:** `Channel` holds five fields; `call` clones each one into `start`, which passes them all on to `launch` (with
  a clippy exception).
- **Why it is too much:** they only travel separately because `Inner` is the part that is shared.
- **Simpler:** put `app_root`, `user_data`, `label` and `ports` into `Inner`. Then `start(self: Arc<Self>, id, opts)`
  and `launch(&self, ...)`, and `Channel` is just `Arc<Inner>`.
- **Check:** `cargo test -p tenacity extension_host`.

### NODE-6: The terminal host runs services nobody asks

`src/vs/platform/terminal/node/ptyHostMain.ts:36-55`, `:72`, `:88-89`,
`src/vs/platform/terminal/node/heartbeatService.ts` · inherited · about -50 lines · risk: low

- **Now:** the host registers a logger channel and a heartbeat ("I'm alive" on a timer) and can delay its start or add
  fake latency through `VSCODE_STARTUP_DELAY` and `VSCODE_LATENCY`.
- **Why it is too much:** Rust only talks to the `ptyHost` channel (`pty_host.rs:155`, `:430`, `:441`), so the timer
  fires for no listener. No script or setting sets the two variables.
- **Simpler:** delete the heartbeat, the logger channel and the delay code. If hung terminals show up one day, the
  heartbeat comes back together with a Rust side that listens (`pty_host.rs:439` already says so).
- **Callers and risk:** latency is also an argument of `PtyService`; removing it there touches more lines, so pass `0`.
- **Worth it although inherited?** Yes, we already changed this file.
- **Check:** `pnpm run test-node`, then open a terminal.

### NODE-7: 36 lines to name a signal that ends up in one log line

`src-tauri/src/services/extension_host_starter.rs:145-181` · ours · about -30 lines · risk: low

- **Now:** a table turns signal numbers into names like `SIGSEGV` for the exit event.
- **Why it is too much:** the only use of the name for a local host is one error line in the console
  (`src/vs/workbench/services/extensions/common/abstractExtensionService.ts:888`). Nothing compares it.
- **Simpler:** keep the four that matter when an extension host dies (`SIGKILL`, `SIGSEGV`, `SIGABRT`, `SIGTERM`) and
  report the rest as `signal <number>`.
- **Check:** `cargo test -p tenacity extension_host`.

### NODE-8: Two small leftovers in `shared_process.rs`

`src-tauri/src/services/shared_process.rs:128-132`, `:56`, `:244` · ours · about -8 lines · risk: low

- **Now:** `may_restart` returns "is another restart allowed?", but both callers (`:152`, `:175`) ignore the answer;
  `running` checks `restarts > MAX_RESTARTS` itself (`:154`). The stage `IpcReady` is published, but every reader only
  asks "Ready or Failed?".
- **Simpler:** `slot.restarts += 1`, and don't publish `IpcReady` (keep using it to trigger `serve_main`).
- **Check:** `cargo test -p tenacity shared_process`; one test (`:326`) uses `IpcReady` as "not ready yet" and can use
  `Starting`.
