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
