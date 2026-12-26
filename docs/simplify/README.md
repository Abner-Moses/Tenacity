# Where Tenacity is more complicated than it needs to be

An audit of the whole program, system by system. It describes; it changes no code.
**All `file:line` references are against commit `834a0730`.** Code moves, so search for the name if a line doesn't match.

## The systems

```
 window (WKWebView)                          Rust main process (src-tauri)
 ┌───────────────────────────────┐  binary   ┌──────────────────────────────┐
 │ workbench shell               │  messages │ main process: app, windows,  │
 │  ├ workbench features         │◄─────────►│   URLs, protocol, menus      │
 │  ├ editor (Monaco) and base   │   ipc     │ Rust services: files,        │
 │  ├ platform services          │           │   storage, native host, …    │
 │  └ extension API, window half │           └──┬─────────┬─────────┬───────┘
 └───────────────┬───────────────┘              │ starts  │         │
                 │ socket through Rust          ▼         ▼         ▼
                 └───────────────────────► extension   shared     pty host
                                           host        process    (terminals)
                                           runs: built-in and     installs
                                           language extensions    extensions
```

| System | File | Whose code | Verdict |
|---|---|---|---|
| Rust main process | [main-process](main-process.md) | ours | right shape, one queue too clever |
| Messages between window and Rust | [ipc](ipc.md) | ours | right shape, two clients where one is enough |
| Rust services | [rust-services](rust-services.md) | ours | right shape, small repetitions |
| The three Node processes | [node-processes](node-processes.md) | both | Electron leftovers |
| Python, Rust and C++ extensions | [language-extensions](language-extensions.md) | ours | close to minimal |
| Build, scripts, dependencies, tests | [build-and-tests](build-and-tests.md) | both | our scripts fine, inherited build far too big |
| Where systems meet | [boundaries](boundaries.md) | both | one odd transport, dead methods |
| Files the app never loads | [unreachable-files](unreachable-files.md) | inherited | 256 files |
| Platform services (TypeScript) | platform-services | inherited | being written |
| Workbench shell | workbench-shell | inherited | being written |
| Workbench features | workbench-features | inherited | being written |
| Extension API | extension-api | inherited | being written |
| Extension management | extension-management | inherited | being written |
| Editor and base library | base-and-editor | inherited | being written |
| Built-in extensions | built-in-extensions | inherited | being written |

## How to read a finding

Each finding has an id, the place, who wrote the code, the lines it would remove, and the risk.

- **ours**: written for Tenacity. Change it freely.
- **inherited**: from Code-OSS. Every change makes the next upstream merge harder, so only clear wins are listed.
- **Line counts** are estimates, except in `unreachable-files.md`, where they are counted.
- **Risk** says what can break: *none* (nothing loads it), *low* (a test or the type checker catches it), *medium* (test
  the running app).
- "Right shape, leave alone" notes are as important as findings. They mark code that looks odd for a good reason.

Validation of input, error handling that protects data, security checks and accessibility are never proposed for removal.
If a finding touches one, it says how it is kept.

## The best simplifications, in order

Value against risk, across the whole program.

| # | What | Lines | Risk | Finding |
|---|---|---|---|---|
| 1 | Remove the Electron archive loader. It can also crash helper programs, so this is a fix too | -260 | low | [NODE-1](node-processes.md) |
| 2 | Stop shipping six unused packages, and three that only the build needs (about 40 MB) | -13 | low | [BUILD-1](build-and-tests.md) |
| 3 | Delete the files nothing loads, first two groups | -32,500 | low | [list](unreachable-files.md) |
| 4 | Check deleted files in the watcher with one sorted pass instead of every pair (2.6 s to 5 ms for 8,000 files) | -7 | low | [RUST-1](rust-services.md) |
| 5 | Delete the web, server, Windows and Linux packaging files | -640 and 9 MB | none | [BUILD-2, BUILD-3](build-and-tests.md) |
| 6 | Delete the build code no command reaches, and two tests that always fail | -4,500 | low | [BUILD-4](build-and-tests.md) |
| 7 | Decide about the three test extensions that cannot run but are built every time | up to -480,000 | low | [BUILD-9](build-and-tests.md) |
| 8 | Remove commands that can never work (tracing, GPU info) and 24 uncalled `nativeHost` methods | -480 | low | [BOUND-3, BOUND-4](boundaries.md) |
| 9 | Talk to the terminal process the way we talk to the shared process | -80 | medium | [BOUND-1](boundaries.md) |
| 10 | Replace the URL queue with one loop per URL | -45 | medium | [MAIN-1](main-process.md) |

Order of work: BOUND-1 before IPC-2 and NODE-4, because all three edit `pty_host.rs`. NODE-2 (the command line program)
waits for an owner decision.

## Recursion

Recursion was checked wherever code was read. In our own code it is the right form each time: it walks a value or a
folder tree of small depth (`Value` in `crates/vscode-ipc`, the test tree in the Python extension, the staging script).
Don't rewrite those as loops.

## A decision to revisit, with its cost

The app ships unbundled source files (W71). That means about 3,500 separate files at start and in the download. A bundler
for exactly this is already in the tree and unused: BUILD-5.

## What was covered

| Part | How |
|---|---|
| `src-tauri/`, `crates/vscode-ipc/`, `preload/preload.js` | read in full |
| `extensions/python`, `extensions/rust`, `extensions/cpp`: `src/` | read in full |
| `scripts/*.mjs`, `.github/workflows/macos.yml` | read in full |
| `src/bootstrap-*.ts`, `src/vs/code/`, pty host and shared process start code | read closely |
| `build/`, `package.json`, `resources/`, `test/`, `.vscode/` | listed, searched for callers, opened where numbers pointed |
| `src/vs/` (1.17 million lines without tests) | import graph over all files; only parts read, see each file |
| Tests of kept features, CSS, generated files, images | not read |

No build and no test of the app was run for this audit. "Nothing calls it" means: searched in every tracked source file,
including names in strings.
