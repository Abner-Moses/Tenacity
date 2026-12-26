# Python support

Goal: Python works out of the box with no Microsoft extensions, and the heavy lifting is done in
Rust. The design is deliberately small: two Rust language servers plus one thin built-in extension.

## Pieces

| need | provided by | notes |
|---|---|---|
| syntax highlighting, brackets, comments | `extensions/python` (grammar + language config) | |
| lint, format, organize imports, quick fixes | **Ruff** (`ruff server`, Rust, Astral) | LSP over stdio |
| types, completion, hover, go-to-definition, references, rename, signature help | **ty** (`ty server`, Rust, Astral) | LSP over stdio. Fallback setting: `tenacity.python.typeServer: "basedpyright"` (Node) if ty can't cover a feature |
| interpreter / venv selection | `extensions/python` | discovers `.venv`, `venv`, any other venv folder in the project root, uv (`uv python find`; when nothing is picked, asked only if there is no venv), Homebrew, `/usr/bin/python3` |
| run file | `src/runFile.ts` | "Run Python File" in the integrated terminal, with the venv activated |
| debugging | **debugpy** (`python -m debugpy.adapter`) | DAP. Offers `uv pip install debugpy` / `pip install debugpy` if it's missing |
| tests | `src/testing.ts`, `src/pytest.ts` (Testing API) | pytest: `--collect-only -q` for discovery, JUnit XML for results |
| notebooks | core notebook UI (kept) | kernels come from Open VSX extensions if the user wants them |

## Built-in extension: `extensions/python`
One extension; don't create a second one. Everything that runs a workspace's code (run, debug, tests,
Select Interpreter) needs workspace trust.

- `package.json`:
  - activation on `onLanguage:python` and `workspaceContains:**/*.py`
  - a `python` debug type
  - commands: Select Interpreter, Run Python File, Restart Language Servers
  - settings: `tenacity.python.interpreter`, `tenacity.python.typeServer`, `tenacity.python.ruff.enable`
- `extensions/python/src/extension.ts`: starts two `vscode-languageclient` clients. They
  use the same `vscode-languageclient` 12 and esbuild pattern (`extensions/esbuild-extension-common.mts`) as the
  other built-in language extensions.
- **Binaries:** bundled at `Tenacity.app/Contents/Resources/tools/{ruff,ty}`. The extension
  finds them through an env var set by the main process (`TENACITY_TOOLS_DIR`). It falls back to
  `ruff`/`ty` on `PATH`, so a user-installed newer version wins only when the user sets it in settings.
- The interpreter choice is saved per workspace and passed to ty as
  `environment.python` / `python-version`, and to debugpy as `python`.

## Getting the binaries
`scripts/fetch-python-tools.mjs`:
- downloads Ruff and ty release archives for `aarch64-apple-darwin` and `x86_64-apple-darwin`
  from their GitHub releases,
- checks each file against the release's published `.sha256`,
- pins versions in `scripts/python-tools.json`. Bump them deliberately, never with "latest" at
  build time.

## Acceptance test (PLAN step 9 gate)
In a fresh `uv init` project with `pytest` and an intentional error (steps: `docs/HAND-CHECKS.md` B1):
1. A Ruff diagnostic and a ty type error both show in Problems.
2. Format on save rewrites the file (Ruff).
3. Go to Definition into a stdlib module works (ty).
4. F5 stops on a breakpoint (debugpy), and variables show.
5. Tests appear in the Testing view and run green/red.
6. Switching the interpreter to another venv updates ty's diagnostics.
