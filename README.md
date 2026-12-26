# Tenacity

A barebones, essential IDE by **Continuum**. It's built on the Code - OSS workbench, with the AI,
cloud services and clutter removed, running on [Tauri](https://tauri.app) with a Rust core
instead of Electron.

- **Essential:** editor, explorer, search, git, terminal, debugger, tasks, notebooks, testing,
  extensions (from [Open VSX](https://open-vsx.org)).
- **No AI, no Microsoft cloud services, no telemetry.**
- **Rust core:** the main process is Rust (Tauri 2). Node runs only
  what must be JavaScript: the extension host, extension management and the terminal backend.
- **Python built in:** Ruff and ty (both Rust) for linting, formatting and type checking, plus
  debugging and tests.
- **macOS first.**

> Status: feature complete and tested on one Mac, not released or signed yet. The last manual checks are the
> `OWNER` lines in [`docs/HAND-CHECKS.md`](docs/HAND-CHECKS.md); the plan is in [`docs/PLAN.md`](docs/PLAN.md).

## Using it

[`docs/USING.md`](docs/USING.md): installing, opening folders, the `tenacity` command, Python, extensions, where
files are stored and the known limits.

## Building (development)

```bash
cargo test --workspace          # Rust core tests
ELECTRON_SKIP_BINARY_DOWNLOAD=1 pnpm install && pnpm run compile   # workbench (TypeScript)
cargo run -p tenacity           # run the app
```

To build the app and a `.dmg` (unsigned, written to `target/release/bundle/`), after the compile above:

```bash
cargo install tauri-cli --version "=2.13.1" --locked   # once
node scripts/fetch-node.mjs
node scripts/fetch-python-tools.mjs
node scripts/stage-resources.mjs
node scripts/bundle-macos.mjs
```

Requirements: macOS, Node 24 (see `.nvmrc`), pnpm via corepack, Rust stable (1.89 or newer).
Details: [`CLAUDE.md`](CLAUDE.md), [`docs/`](docs/) and the design notes in
[`docs/BRANDING.md`](docs/BRANDING.md).

To contribute, read [`CONTRIBUTING.md`](CONTRIBUTING.md). Report security problems as described in
[`SECURITY.md`](SECURITY.md).

## Credits and license

Tenacity is based on Code - OSS by Microsoft, licensed under the MIT License
([source](https://github.com/microsoft/vscode)). Copyright (c) Microsoft Corporation. See
[`LICENSE.txt`](LICENSE.txt) and [`ThirdPartyNotices.txt`](ThirdPartyNotices.txt).

The UI font, JetBrains Mono, is copyright JetBrains and licensed under the SIL Open Font License 1.1
([`OFL.txt`](src/vs/workbench/browser/media/fonts/jetbrains-mono/OFL.txt)).
