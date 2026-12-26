# Developing Tenacity

Set up, build, run, test and debug. For how the app works inside, read [`ARCHITECTURE.md`](ARCHITECTURE.md); for what
we accept and how to send a change, [`CONTRIBUTING.md`](../CONTRIBUTING.md).

## Set up a Mac (once)

You need macOS, the Xcode command-line tools (`xcode-select --install`) and Rust stable 1.89 or newer
([rustup](https://rustup.rs)). Then:

```bash
brew install node@24
export PATH="/opt/homebrew/opt/node@24/bin:$PATH"      # Homebrew doesn't link node@24
export ELECTRON_SKIP_BINARY_DOWNLOAD=1 PLAYWRIGHT_SKIP_BROWSER_DOWNLOAD=1
corepack enable                                        # gives you pnpm; if missing: npm i -g corepack

pnpm install                                           # about 3 min the first time
pnpm run compile                                       # about 1 min: workbench and extensions, into out/
node scripts/fetch-python-tools.mjs                    # Ruff and ty, for the Python extension
```

Put the two `export` lines in your shell profile, or repeat them in each new shell. Any Node 24 at or above the version in
`.nvmrc` works.

## Run it

```bash
cargo run -p tenacity -- ~/some/folder
```

A debug build reads the workbench from `out/` in your checkout, and keeps its settings apart from the released app's (in
`~/Library/Application Support/tenacity-dev` and `~/.tenacity-dev`). Delete those two folders for a clean start.
Recent and trusted folders are the exception: every build keeps them in `~/.tenacity-shared`. To touch nothing of your own,
start the binary with a scratch `HOME` and `VSCODE_APPDATA`. Only one
debug build runs at a time: a second one hands its folder to the first and exits.

## Change something

| you changed | rebuild with | then |
|---|---|---|
| TypeScript in `src/` | `pnpm run transpile-client` (about 2 s, no type check) | **Developer: Reload Window** in the app |
| Rust or `preload/preload.js` | `cargo run -p tenacity` (about 5 s) | the app starts again |
| a built-in extension | `pnpm run gulp compile-extension:<name>` | **Developer: Reload Window** |

`pnpm run watch-client-transpile` keeps `out/` up to date while you edit. None of these check types:
`pnpm run typecheck-client` does (about 15 s).

## Test

```bash
pnpm run typecheck-client        # types
pnpm run valid-layers-check      # nothing imports across layers
pnpm run compile                 # the full build
pnpm run test-node --workers 4   # about 10,000 unit tests
cargo test --workspace           # Rust
```

All five must pass before a change goes in. Get the types right first: compiling half-finished TypeScript leaves broken
files in `out/`, and the app then opens an empty window.

To run less:

```bash
pnpm run test-node --run src/vs/base/test/common/strings.test.ts   # one file
pnpm run test-node --grep "some test name"                         # by name; no extra -- before the option
cargo test -p tenacity open_files                                  # one Rust module
(cd extensions/python && pnpm test)                                # the Python extension
```

No runner loads the tests under `test/electron-browser`: they compile, but a green run says nothing about them.

What automated tests can't see (menus, dialogs, webviews, debugging) is listed step by step in
[`HAND-CHECKS.md`](HAND-CHECKS.md).

## Debug

Start the app with its log in a file:

```bash
cargo build -p tenacity && ./target/debug/tenacity ~/some/folder 2> ~/tenacity.log
```

| in the log | means |
|---|---|
| `[renderer] …` | an error from the workbench's console (debug builds only). The first one is usually the real problem |
| `NotImplemented … 'channel.method'` | the workbench called a method that isn't ported: [add it](../src-tauri/src/services/README.md) |
| `ignoring IPC message on unported channel 'vscode:…'` | a named message that nothing handles; often harmless |
| `vscode-file: refused …` | a page asked for a file outside the allowed folders |

- **Inspect the window:** in a debug build, Safari > Develop > your Mac > Tenacity. Turn on the Develop menu in Safari's
  settings first. Released builds have no inspector (W72).
- **Workbench, extension host and shared process logs** are in `logs/<start time>` in the user data folder.
- **Blank or unstyled window?** Run `pnpm run compile` again. In a debug build the page loads each CSS file through an
  import map built from `out/` (W22), so a missing file means missing styles.

| variable (debug builds only) | effect |
|---|---|
| `TENACITY_APP_ROOT` | read `out/` and `extensions/` from another checkout |
| `TENACITY_NODE` | run the Node processes with this Node |

## Build the app

```bash
cargo install tauri-cli --version "=2.13.1" --locked   # once
pnpm run compile
node scripts/fetch-node.mjs                            # once: the Node that ships in the app
node scripts/fetch-python-tools.mjs                    # once: Ruff and ty
node scripts/stage-resources.mjs                       # collects what ships into .build/stage
node scripts/bundle-macos.mjs                          # Tenacity.app and Tenacity.dmg
```

The results are in `target/release/bundle/`. **Always run the stage step after compiling:** the bundle packs
`.build/stage`, so without it you ship the previous build. Test there anything that touches files, processes, permissions
or webviews, because a few bugs exist only in the packaged app. To see its log:
`open -a <path to Tenacity.app> --stderr ~/tenacity.log ~/some/folder`.

The app isn't signed or notarized yet. CI builds the `.dmg` when the macOS workflow is started by hand and for `v*` tags.

## Things that will surprise you

- **The browser is WebKit, not Chromium.** Chromium-only APIs are missing (`requestIdleCallback`, `EditContext`, …). Check
  that the feature exists; never check for the browser's name.
- **Tauri treats `vscode-file://` as a remote site.** The page reaches Rust only because
  `src-tauri/capabilities/workbench.json` allows it.
- **A plain `fn` Tauri command runs on the main thread.** Make it `async fn` if it can block.
- **RPC integers are 32-bit**, encoded as upstream does it (a negative number takes 5 bytes). Tests pin the exact bytes.
- **A packaged app takes other code paths than a debug build** (`environmentService.isBuilt`), and no automated test runs
  them. Syntax highlighting was broken only there. Try the packaged app after changing how files or modules are found.
- **Leave a window setting out when it is empty.** The workbench reads an empty `filesToOpenOrCreate` list as "open these
  files" and skips the saved tabs.
- **The debug user data folder's name is in two places**, `src-tauri/src/window_config.rs` and
  `src/vs/platform/environment/node/userDataPath.ts`. Keep them the same.
- **`target/` only grows.** Cargo never deletes old builds, and each worktree has its own. `cargo clean --profile dev` frees
  the space and keeps the packaged app; remove a worktree once its branch is merged.
- **A new git worktree needs its own `pnpm install`.** `build/` and many extensions have their own `node_modules`.
- **"Could not resolve host"** from `cargo` or `pnpm` is a passing DNS problem: try again.
