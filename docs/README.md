# Documentation

| I want to… | read |
|---|---|
| use the app | [USING](USING.md) |
| build, run, test or debug it | [DEVELOPING](DEVELOPING.md) |
| send a change | [CONTRIBUTING](../CONTRIBUTING.md) |
| understand how it works | [ARCHITECTURE](ARCHITECTURE.md) |
| know why something differs from VS Code | [WORKAROUNDS](WORKAROUNDS.md): every difference, numbered `W1`, `W2`, … |
| know why something was decided | [DECISIONS](DECISIONS.md) |
| remove a feature, or see what depends on it | [FEATURES](FEATURES.md) |
| find code worth simplifying | [simplify](simplify/README.md) |
| add a main-process service in Rust | [services/README](../src-tauri/src/services/README.md) |
| work on Python support | [PYTHON](PYTHON.md) |
| change colours, fonts or the logo | [BRANDING](BRANDING.md) |
| check the running app by hand | [HAND-CHECKS](HAND-CHECKS.md) |
| see what is done and what is left | [PLAN](PLAN.md) |
| report a security problem | [SECURITY](../SECURITY.md) |

**For the maintainers and their AI agents:** [HANDOFF](HANDOFF.md) (where work stopped), [ROADMAP](ROADMAP.md) and
[CODEX-ROADMAP](CODEX-ROADMAP.md) (tasks), [BRANCHES](BRANCHES.md), [RECOVERY](RECOVERY.md).

**History:** [AUDIT](AUDIT.md) (how VS Code used Electron), [STRIPPED](STRIPPED.md) (what was removed, and when),
[reviews](reviews/) (past code reviews).

## Words used here

| word | meaning |
|---|---|
| upstream | Code-OSS 1.150.0, the open-source part of VS Code that Tenacity started from |
| workbench | the whole user interface: a web page inside the app window |
| main process | the Rust program that owns windows, files and menus (Electron's role in VS Code) |
| channel | one service the workbench calls over RPC, such as `storage` or `localFilesystem` |
| extension host | the Node process that runs extensions |
| shared process | the Node process that installs and updates extensions |
| pty host | the Node process that runs terminals |
| webview | a sandboxed web page inside the workbench, such as a Markdown preview |
| strip, port | delete a feature; rewrite a main-process service in Rust |
| gates | the checks that must pass before a commit ([Test](DEVELOPING.md#test)) |
