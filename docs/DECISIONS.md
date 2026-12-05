# Decisions (owner-approved)

| date | decision |
|---|---|
| 2026-12-01 | Build on Code-OSS 1.150.0, imported as our own code in one initial commit. No fork history, no upstream-tracking machinery. |
| 2026-12-01 | Product name **Tenacity OSS**, publisher **Continuum**, bundle id `com.continuum.tenacity-oss`, URL scheme `tenacity://`, data folder `~/.tenacity-oss`. |
| 2026-12-01 | Tauri 2 replaces Electron. **Rust is the main process.** Node only where JavaScript is unavoidable (extension host, extension management, terminal backend for now). |
| 2026-12-01 | **macOS first.** Windows later. Linux ignored for now. |
| 2026-12-01 | Remove **all AI** (Copilot, Agents window, agent host, chat, MCP, inline chat, voice, …). Extension API namespaces stay as inert no-ops. |
| 2026-12-01 | Remove **everything tied to Microsoft cloud services**, including GitHub integration (`github`, `github-authentication`). **Keep git.** |
| 2026-12-01 | Keep an extensions marketplace: **Open VSX**. |
| 2026-12-01 | Remove: integrated browser, screenshot tool, process explorer, remote development, extra themes, profiles UI. |
| 2026-12-01 | Add the **foundations** of an update system (Tauri updater, no release server yet). |
| 2026-12-01 | Python support built in, Rust-based: **Ruff + ty**, plus a thin built-in extension (interpreter picker, run, debugpy, pytest). |
| 2026-12-01 | Engineering style: *ponytail* (the smallest complete change) + Pragmatic Programmer habits. Strip, port, test. Nothing else. |
| 2026-12-05 | Delete the Settings Sync leftovers and all dead code the strip left behind (`isMachineScoped`, `SETTINGS_SYNC`, `--do-not-sync`, policy plumbing, Copilot mission control, agents/sessions window). |
| 2026-12-05 | Remove the built-in extensions grunt, gulp, jake and the grammars hlsl, shaderlab, razor, pug, groovy, julia, clojure, fsharp, vb, coffeescript. |
| 2026-12-05 | Delete the Markdown rich-link cards and the `linkPresentation` proposed API completely (opening commit links in the local repo is kept). "Make it functional for what we need; add extension support as we proceed." |
| 2026-12-05 | Native dialogs (ROADMAP 3.1) use **`tauri-plugin-dialog`**. |
| 2026-12-05 | Keep dialogs simple: plugin only. A picker that may choose files *or* folders (File > Open…) picks files; folders open with File > Open Folder…. Message boxes: no checkbox, at most 3 buttons. |
| 2026-12-05 | `tenacity <folder>` reaches a running app through a plain Unix socket in the user data folder (std only, no `tauri-plugin-single-instance`). |
| 2026-12-05 | The `tenacity` shell command installs like VS Code: a symlink in `/usr/local/bin`, with the macOS admin prompt when needed. |
| 2026-12-05 | `tenacity://` URLs (3.8) and Finder/Dock open-file events (3.9) are written now but tested by hand only once Level 8 packaging builds a real .app. |
| 2026-12-05 | Add new built-in language extensions (Python, Rust, C/C++ and more) once the extension host runs (after Level 4). |
| 2026-12-05 | Senior engineers (reviewers) run on Opus 5.5; agents work from self-contained task briefs (CLAUDE.md). |
