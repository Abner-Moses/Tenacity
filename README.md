<p align="center"><img src="resources/tenacity/logo-day.svg" alt="Tenacity logo: a pixel-art lighthouse by day" width="128"></p>

# Tenacity

A barebones, essential code editor for the Mac, by **Continuum**. It is the VS Code workbench you already know, with the
AI, cloud services and clutter removed, running on a Rust core ([Tauri](https://tauri.app)) instead of Electron.

- **The essentials, unchanged:** editor, explorer, search, git, terminal, debugger, tasks, notebooks, testing.
- **No AI, no Microsoft cloud services, no telemetry.**
- **Extensions** from [Open VSX](https://open-vsx.org), with their signatures checked.
- **Python built in:** linting and formatting with Ruff, types with ty, debugging and pytest.
- **A Rust main process.** Node runs only what has to be JavaScript: extensions, their management, and the terminal
  backend.

> **Status:** feature complete and tested on one Mac, but not released or signed yet. macOS only; Windows comes later.
> What is left is in the [plan](docs/PLAN.md).

## Get it

There is no download yet: [build the app](docs/DEVELOPING.md#build-the-app), then read [Using Tenacity](docs/USING.md).

To run it from source, after the [one-time setup](docs/DEVELOPING.md#set-up-a-mac-once):

```bash
cargo run -p tenacity -- ~/some/folder
```

## Learn more

- [Using Tenacity](docs/USING.md): opening folders, the `tenacity` command, Python, extensions, known limits
- [Developing](docs/DEVELOPING.md): set up, build, test, debug
- [Architecture](docs/ARCHITECTURE.md): how the pieces fit together
- [All documentation](docs/README.md)

Contributions are welcome: start with [CONTRIBUTING.md](CONTRIBUTING.md). Report security problems as described in
[SECURITY.md](SECURITY.md).

## Credits and license

Tenacity is based on Code - OSS by Microsoft, licensed under the MIT License
([source](https://github.com/microsoft/vscode)). Copyright (c) Microsoft Corporation. See
[`LICENSE.txt`](LICENSE.txt) and [`ThirdPartyNotices.txt`](ThirdPartyNotices.txt).

The UI font, JetBrains Mono, is copyright JetBrains and licensed under the SIL Open Font License 1.1
([`OFL.txt`](src/vs/workbench/browser/media/fonts/jetbrains-mono/OFL.txt)).
