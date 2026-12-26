# Language extensions: Python, Rust, C++

**What it is.** Three built-in extensions that find a language server on the machine and start it. Python also runs
files, debugs and runs pytest. Files: `extensions/python/src/` (6 files, 507 lines without tests), `extensions/rust/src/`
(2 files, 122) and `extensions/cpp/src/` (2 files, 90). Entry points: `extension.ts`, `rustMain.ts`, `cppMain.ts`.

**Is the shape right?** Yes, this is about as small as it gets. Specifically right, leave alone:

- `parseJunit` (`extensions/python/src/pytest.ts:55`) reads XML with a regular expression. The input comes from pytest
  only, it is tested, and an XML library would be a new dependency for 15 lines.
- `collect` in `extensions/python/src/testing.ts:98` is recursive. It walks a test tree of file, class, function: known
  depth, one line. A loop would be longer.
- The workspace trust checks before every start of a program from the workspace. Never remove these.
- `isExecutable`, "find the server" and "not found, don't show again" exist once per extension. Sharing them would need
  an import across extension packages to save about 40 stable lines. Do it when a fourth language arrives.

All findings are in our own code.

### LANG-1: Every run, debug and test start asks `uv` first, then usually ignores the answer

`extensions/python/src/tools.ts:44-64` · ours · about 0 lines, one process start less each time · risk: low

- **Now:** `resolveInterpreter` calls `discoverInterpreters`, which looks for virtual environments, then runs
  `uv python find` (up to 5 seconds), then checks Homebrew and the system. Then it takes the first entry, which is the
  project's `.venv` whenever there is one.
- **Why it is too much:** the full list is only needed for the "Select Interpreter" menu. Without a picked interpreter,
  pressing Run, F5 or saving a test file pays for it every time.
- **Simpler:** make the finder an async generator. The menu collects everything; `resolveInterpreter` stops at the first
  result, so `uv` only runs when there is no virtual environment.
  ```ts
  for await (const i of findInterpreters(folder)) { return i.path; }
  return 'python3';
  ```
- **Callers and risk:** `runFile.ts:23`, `debug.ts:36`, `testing.ts:44` and `:101`, the menu in `extension.ts:90`.
  Order and result stay the same.
- **Check:** the extension's `test/tools.test.ts`.

### LANG-2: The Rust lookup takes four things as parameters so a test can fake them

`extensions/rust/src/serverLookup.ts:8-41`, `extensions/rust/src/rustMain.ts:15-24`, `:39-44` · ours · about -15 lines ·
risk: low

- **Now:** an interface `LookupEnv` carries the home folder, PATH, a `rustup` function and an `isExecutable` function.
  The `rustup` answer has three meanings: a path, `undefined` ("not installed") and `null` ("no rustup").
- **Why it is too much:** there is one real implementation. The C++ extension does the same job with a plain function
  (`extensions/cpp/src/server.ts:18`).
- **Simpler:** ask rustup first in `rustMain.ts`, then call `findServer(setting, known, pathEnv, isExecutable)` like C++.
  `known` is `[rustupPath]` when rustup answered, `[]` when it said "not installed", and the `~/.cargo/bin` path when
  there is no rustup. In the middle case leave `~/.cargo/bin` out of PATH too.
- **Callers and risk:** that middle case matters: `~/.cargo/bin/rust-analyzer` exists even when the component does not,
  and would fail to start. The current test covers it; keep that test.
- **Check:** `node --test extensions/rust/src/test/serverLookup.test.ts`.

### LANG-3: Python's servers start one after the other through a list that needs filtering

`extensions/python/src/extension.ts:67-88` · ours · about -3 lines · risk: low

- **Now:** each `startServer` is awaited and pushed to `started`, then empty results are filtered out with a type guard.
- **Simpler:** push the promises and `await Promise.all(started)`. The type server no longer waits for Ruff.
- **Callers and risk:** `restart` already queues whole restarts, so two sets can't overlap.
- **Check:** open a Python file: Ruff and ty diagnostics both appear.

### Bugs seen on the way (not fixed)

- `extensions/cpp/src/cppMain.ts:16`: "Restart Server" does nothing when clangd was not found at start
  (`client?.restart()` on no client). After installing clangd the user must reload the window. Rust's version
  (`rustMain.ts:73`) stops and starts, which handles it.
- `extensions/python/src/extension.ts:22`: an interpreter picked once from the menu always beats the
  `tenacity.python.interpreter` setting, and no menu entry clears the pick. Changing the setting later has no effect in
  that workspace.
