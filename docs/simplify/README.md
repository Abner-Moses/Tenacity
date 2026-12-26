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
| Platform services (TypeScript) | [platform-services](platform-services.md) | inherited | right shape, one popup list and one service far too big |
| Workbench shell | [workbench-shell](workbench-shell.md) | inherited | right shape, small leftovers |
| Workbench features | [workbench-features](workbench-features.md) | inherited | right shape, leftovers of removed features |
| Extension API | [extension-api](extension-api.md) | inherited | right shape, an unused sign-in client |
| Extension management | [extension-management](extension-management.md) | inherited | written for three places, only one exists |
| Editor and base library | [base-and-editor](base-and-editor.md) | inherited | leave alone, except features that cannot run |
| Built-in extensions | [built-in-extensions](built-in-extensions.md) | inherited | right shape, browser builds and dead reporting |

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
| 2 | Remove the unused OAuth sign-in client with its local web server and token storage | -1,900 | low | [API-1](extension-api.md) |
| 3 | Stop shipping six unused packages, and three that only the build needs (about 40 MB) | -13 | low | [BUILD-1](build-and-tests.md) |
| 4 | Delete the files nothing loads, first two groups | -32,500 | low | [list](unreachable-files.md) |
| 5 | Check deleted files in the watcher with one sorted pass instead of every pair (2.6 s to 5 ms for 8,000 files) | -7 | low | [RUST-1](rust-services.md) |
| 6 | Remove Microsoft's usage reporting and experiment client from the built-in extensions | -500 | low | [EXT-2](built-in-extensions.md) |
| 7 | Delete the web, server, Windows and Linux packaging, and the build code no command reaches | -5,100 and 9 MB | low | [BUILD-2, 3, 4](build-and-tests.md) |
| 8 | Delete Monaco as a product; every compile gets faster | -20,000 | low | [EDIT-2](base-and-editor.md), [BUILD-7](build-and-tests.md) |
| 9 | Reduce the diagnostics service to its one used method, with a loop instead of recursion | -600 | low | [PLAT-2](platform-services.md) |
| 10 | Delete the graphics-card renderer that needs a private Microsoft package | -4,700 | medium | [EDIT-1](base-and-editor.md) |

Next in line: dead commands and `nativeHost` methods ([BOUND-3, BOUND-4](boundaries.md), -480), the popup list
([PLAT-1](platform-services.md), -1,500), the modal sidebar ([SHELL-1](workbench-shell.md), -250), the terminal process
transport ([BOUND-1](boundaries.md), -80), the URL queue ([MAIN-1](main-process.md), -45), remote and web extension servers
([EXTM-1](extension-management.md), -800), and the three test extensions that cannot run
([BUILD-9](build-and-tests.md), up to -480,000 lines of samples).

Order of work: BOUND-1 before IPC-2 and NODE-4, because all three edit `pty_host.rs`. NODE-2 (the command line program)
waits for an owner decision.

## Done so far

First round, merged 2026-12-26 (about 85,000 lines fewer): rows 1, 4, 5 and 7 of the table, most of row 3, BOUND-1,
BOUND-3, BOUND-4 and MAIN-1, the private marketplace and the browser-only extension services. The findings keep their old
line numbers. `git log --grep=simplify` lists every change.

Second round, 2026-12-26 (about 35,000 lines fewer): rows 2, 6, 8, 9 and the private-package half of row 10, and all the bugs
below. The table is done, except the second renderer of EDIT-1 (`editor.experimentalGpuAcceleration: on`), an owner decision.

## Recursion

Recursion was checked wherever code was read. Two places are simpler as a loop:

- the folder scan in the diagnostics service ([PLAT-2](platform-services.md)),
- the dependency search when an install is undone ([EXTM-3](extension-management.md)).

Everywhere else it is the right form, because the data is a tree of small depth: `Value` in `crates/vscode-ipc`, the test
tree in the Python extension, the staging script, `when` conditions, JSON, the diff algorithm, settings groups.

## Decisions to revisit, with their cost

These are recorded decisions, not mistakes. The numbers are here so the owner can look at them again.

| Decision | Cost | Details |
|---|---|---|
| The app ships unbundled source files (W71) | about 3,500 files at start and in the download; an unused bundler is in the tree | [BUILD-5](build-and-tests.md) |
| `platform/github` is kept for the extension API | about 40,000 lines with tests; no extension here uses it | [platform-services](platform-services.md) |
| Proposed chat types stay as inert shapes | about 5,000 lines | [extension-api](extension-api.md) |
| Calls to the null telemetry service stay | 221 lines with calls in 122 files, plus 570 lines of event descriptions | search `publicLog2` |
| The rounded layout stays as a setting (W61) | 5,600 lines | [workbench-features](workbench-features.md) |
| The command line program is still in the tree | 1,600 lines | [NODE-2](node-processes.md) |

## Bugs found on the way

All fixed: helper programs could crash (NODE-1), build tests that always failed ([BUILD-4](build-and-tests.md)), an unescaped
variable name ([FEAT-4](workbench-features.md)), a broken settings link ([extension-management](extension-management.md)), a
`return` that should be `continue` ([extension-api](extension-api.md)), calls to missing commands
([EXT-3](built-in-extensions.md)), and a loop limit that never triggered ([SHELL-3](workbench-shell.md)).

## What was covered

| Part | How |
|---|---|
| `src-tauri/`, `crates/vscode-ipc/`, `preload/preload.js` | read in full |
| `extensions/python`, `extensions/rust`, `extensions/cpp`: `src/` | read in full |
| `scripts/*.mjs`, `.github/workflows/macos.yml` | read in full |
| `src/bootstrap-*.ts`, `src/vs/code/`, pty host and shared process start code | read closely |
| `build/`, `package.json`, `resources/`, `test/`, `.vscode/` | listed, searched for callers, opened where numbers pointed |
| `src/vs/` (1.17 million lines without tests) | import graph over all files; functions ranked by length and nesting; only some of the worst and most used read. Each file says which |
| Inherited built-in extensions | ranked the same way; only the parts named in the file read |
| Tests of kept features, CSS, generated files, images | not read |

No build and no test of the app was run for this audit. "Nothing calls it" means: searched in every tracked source file,
including names in strings.
