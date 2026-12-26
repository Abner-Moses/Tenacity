<div align="center">

<img src="resources/tenacity/logo-day.svg" alt="Tenacity logo: a pixel-art lighthouse by day" width="128">

# Tenacity

**The essential code editor for the Mac.**<br>
The VS Code workbench you know, on a Rust core. No AI, no telemetry, no Electron.

[![CI](https://github.com/Abner-Moses/Tenacity/actions/workflows/macos.yml/badge.svg?branch=main)](https://github.com/Abner-Moses/Tenacity/actions/workflows/macos.yml)
[![Release](https://img.shields.io/github/v/release/Abner-Moses/Tenacity?include_prereleases&color=C46535)](https://github.com/Abner-Moses/Tenacity/releases)
[![License: MIT](https://img.shields.io/badge/license-MIT-C46535)](LICENSE.txt)
![Platform: macOS 12 or newer](https://img.shields.io/badge/macOS-12%2B-C46535)

[Download](https://github.com/Abner-Moses/Tenacity/releases) ·
[User guide](docs/USING.md) ·
[Build it](docs/DEVELOPING.md) ·
[Contribute](CONTRIBUTING.md)

<img src="docs/images/editor.png" alt="Tenacity with a Python project open: file explorer, editor, minimap and a terminal running the program" width="900">

</div>

> [!NOTE]
> Tenacity is an early pre-release, tested on one Mac so far and not yet signed by Apple. Expect rough edges, and please
> [report them](https://github.com/Abner-Moses/Tenacity/issues/new/choose).

## Why Tenacity

- **The essentials, unchanged.** Editor, search, git, terminal, debugger, tasks, notebooks and testing work the way they
  do in VS Code.
- **Nothing you didn't ask for.** No AI features, no Microsoft cloud services, no telemetry.
- **A Rust main process.** [Tauri](https://tauri.app) and the Mac's own web view replace Electron. Node runs only what has
  to be JavaScript: extensions, their management and the terminal backend.
- **Python built in.** Linting and formatting with Ruff, types with ty, debugging and pytest.
- **Open extensions.** They come from [Open VSX](https://open-vsx.org), and their signatures are checked.

<div align="center">
<img src="docs/images/source-control.png" alt="The Source Control view: a changed file, the commit button, the commit graph and the diff" width="900">
</div>

## Install

You need a Mac with Apple silicon and macOS 12 or newer.

1. Download `Tenacity.dmg` from the [releases page](https://github.com/Abner-Moses/Tenacity/releases) and drag Tenacity into
   Applications.
2. Open it. macOS blocks it the first time, because the app isn't signed by Apple yet. If you trust this download, choose
   **Open Anyway** in **System Settings > Privacy & Security**.

There are no automatic updates yet. [Using Tenacity](docs/USING.md) covers the `tenacity` command, Python, extensions and
known limits.

## Build from source

After the [one-time setup](docs/DEVELOPING.md#set-up-a-mac-once):

```bash
cargo run -p tenacity -- ~/some/folder
```

## Documentation

| | |
|---|---|
| [Using Tenacity](docs/USING.md) | install, open folders, languages, extensions |
| [Developing](docs/DEVELOPING.md) | set up, build, test, debug, package |
| [Architecture](docs/ARCHITECTURE.md) | how the pieces fit together |
| [Plan](docs/PLAN.md) | what is done and what comes next, such as Windows |
| [All documentation](docs/README.md) | everything else |

## Contributing

Bug reports and small, focused pull requests are welcome. Start with [CONTRIBUTING.md](CONTRIBUTING.md) and the
[code of conduct](CODE_OF_CONDUCT.md). Report security problems privately, as described in [SECURITY.md](SECURITY.md).

## Credits and license

Tenacity is made by **Continuum** and released under the [MIT License](LICENSE.txt). It is based on
[Code - OSS](https://github.com/microsoft/vscode), copyright (c) Microsoft Corporation, also under the MIT License. It is not
affiliated with or endorsed by Microsoft. Other components are listed in [`ThirdPartyNotices.txt`](ThirdPartyNotices.txt).

The UI font, JetBrains Mono, is copyright JetBrains and licensed under the SIL Open Font License 1.1
([`OFL.txt`](src/vs/workbench/browser/media/fonts/jetbrains-mono/OFL.txt)).
