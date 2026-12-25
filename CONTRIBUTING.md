# Contributing to Tenacity OSS

## What we accept

Tenacity OSS is a small IDE, and the work is to **strip, port and test**: remove what isn't essential
from the Code - OSS workbench, move the main process to Rust, and cover it with tests.

- macOS only for now. Windows comes later; Linux is out of scope.
- No AI features, Microsoft cloud services or telemetry.
- No new features or dependencies beyond what a change needs. Open an issue first if unsure.

## Setup

See [Building](README.md#building-development) in the README. [`CLAUDE.md`](CLAUDE.md) has the
new-Mac setup, the repository layout and the working rules.

## Before you open a pull request

All of these must pass:

```bash
pnpm run typecheck-client
pnpm run valid-layers-check
pnpm run compile
pnpm run test-node
cargo test --workspace
```

- Keep commits small and scoped, with an imperative subject (`main: port storage channel`).
- Record every workaround or extra script in [`docs/WORKAROUNDS.md`](docs/WORKAROUNDS.md), in the
  same commit.
- Add the notice for any third-party code you bring in.
- Report security problems privately: see [`SECURITY.md`](SECURITY.md).

## License

Contributions are licensed under the [MIT License](LICENSE.txt). Keep the existing copyright notices.
