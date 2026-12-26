# Contributing to Tenacity

## What we accept

Tenacity is a small IDE, and the work is to **strip, port and test**: remove what isn't essential
from the Code - OSS workbench, move the main process to Rust, and cover it with tests.

- macOS only for now. Windows comes later; Linux is out of scope.
- No AI features, Microsoft cloud services or telemetry.
- No new features or dependencies beyond what a change needs. Open an issue first if unsure.

## Make a change

1. Set up your Mac and run the app: [Developing](docs/DEVELOPING.md).
2. Find your way around: [Architecture](docs/ARCHITECTURE.md).
3. Make the smallest change that fully solves the problem, with a test for any new logic.
4. Run all five [checks](docs/DEVELOPING.md#test). They must pass.

[`CLAUDE.md`](CLAUDE.md) and [`AGENTS.md`](AGENTS.md) are instructions for the maintainers' AI agents; you don't need them.

## Before you open a pull request

- Keep commits small and scoped, with an imperative subject (`main: port storage channel`).
- Kept features behave like VS Code. Record any difference, workaround or extra script in
  [`docs/WORKAROUNDS.md`](docs/WORKAROUNDS.md), in the same commit.
- Add the notice for any third-party code you bring in.
- Report security problems privately: see [`SECURITY.md`](SECURITY.md).

## License

Contributions are licensed under the [MIT License](LICENSE.txt). Keep the existing copyright notices.
