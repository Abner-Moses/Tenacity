# Tenacity OSS

A barebones, essential IDE by **Continuum**. It's built on the Code - OSS workbench, with the AI,
cloud services and clutter removed, running on [Tauri](https://tauri.app) with a Rust core
instead of Electron.

- **Essential:** editor, explorer, search, git, terminal, debugger, tasks, notebooks, testing,
  extensions (from [Open VSX](https://open-vsx.org)).
- **No AI, no Microsoft cloud services, no telemetry.**
- **Rust core:** the main process is Rust (Tauri 2). Node runs only the extension host.
- **Python built in:** Ruff and ty (both Rust) for linting, formatting and type checking, plus
  debugging and tests.
- **macOS first.**

> Status: early port. See [`docs/PLAN.md`](docs/PLAN.md).

## Building (development)

```bash
cargo test --workspace          # Rust core tests
ELECTRON_SKIP_BINARY_DOWNLOAD=1 pnpm install && pnpm run compile   # workbench (TypeScript)
cargo run -p tenacity           # run the app
```

Requirements: macOS, Node 24 (see `.nvmrc`), pnpm via corepack, Rust stable (1.89 or newer).
Details: [`CLAUDE.md`](CLAUDE.md), [`docs/`](docs/) and the design notes in
[`docs/BRANDING.md`](docs/BRANDING.md).

To contribute, read [`CONTRIBUTING.md`](CONTRIBUTING.md). Report security problems as described in
[`SECURITY.md`](SECURITY.md).

## Credits and license

Tenacity OSS is based on Code - OSS by Microsoft, licensed under the MIT License
([source](https://github.com/microsoft/vscode)). Copyright (c) Microsoft Corporation. See
[`LICENSE.txt`](LICENSE.txt) and [`ThirdPartyNotices.txt`](ThirdPartyNotices.txt).

The UI font, JetBrains Mono, is copyright JetBrains and licensed under the SIL Open Font License 1.1
([`OFL.txt`](src/vs/workbench/browser/media/fonts/jetbrains-mono/OFL.txt)).
