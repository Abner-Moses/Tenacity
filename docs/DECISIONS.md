# Decisions

| date | decision and why |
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
| 2026-12-05 | Delete the Markdown rich-link cards and the `linkPresentation` proposed API completely (opening commit links in the local repo is kept). Keep it functional for what is needed; add extension support as the need appears. |
| 2026-12-05 | Native dialogs (ROADMAP 3.1) use **`tauri-plugin-dialog`**. |
| 2026-12-05 | Keep dialogs simple: plugin only. A picker that may choose files *or* folders (File > Open…) picks files; folders open with File > Open Folder…. Message boxes: no checkbox, at most 3 buttons. |
| 2026-12-05 | `tenacity <folder>` reaches a running app through a plain Unix socket in the user data folder (std only, no `tauri-plugin-single-instance`). |
| 2026-12-05 | The `tenacity` shell command installs like VS Code: a symlink in `/usr/local/bin`, with the macOS admin prompt when needed. |
| 2026-12-05 | `tenacity://` URLs (3.8) and Finder/Dock open-file events (3.9) are written now but tested by hand only once Level 8 packaging builds a real .app. |
| 2026-12-05 | Add new built-in language extensions (Python, Rust, C/C++ and more) once the extension host runs (after Level 4). |
| 2026-12-05 | Senior reviewers run on Opus 5.5, and agents work from self-contained task briefs (CLAUDE.md), so each task needs little context. |
| 2026-12-16 | Palette: five swatches `#C46535`, `#CB6F44`, `#D28058`, `#D79070`, `#DB9F84`. Sky blue is dropped. A muted terracotta reads better in long sessions than the earlier bright orange. |
| 2026-12-16 | Buttons use the deeper `#B45D31`, because white text on `#C46535` is only 3.99:1 and on `#B45D31` it is 4.61:1 (WCAG AA needs 4.5:1). |
| 2026-12-16 | Slogan: **Take control**. The logo and app icon stay unchanged. |
| 2026-12-16 | Fonts: JetBrains Mono for UI text, the system font for file and folder names, and the editor and terminal font unchanged (Menlo). |
| 2026-12-16 | Flat layout: `workbench.experimental.modernUI` defaults to false (W61). |
| 2026-12-16 | All UI icons are orange, except semantic ones: error red, warning yellow, test pass and fail. Color keeps its meaning where it carries information. |
| 2026-12-16 | No "built with" credit line in the UI. Credits live in the README and the license files. |
| 2026-12-17 | Keychain (ROADMAP 3.6): the Rust `encryption` channel uses the `security-framework` crate (macOS Keychain) plus `aes-gcm`, not `keyring`. Claude takes 3.6 because Codex has been inactive since 2026-12-02. |
| 2026-12-26 | Claude agents run on the newest model of each tier: Opus 5.6 (lead and senior reviews), Sonnet 5.6 (developers, testers), Haiku 5.5 (juniors, writers; there is no Haiku 5.6). Replaces the 2026-12-05 Opus 5.5 row. Briefs use the aliases `opus`, `sonnet`, `haiku`, so a new model needs no brief changes. |
| 2026-12-26 | Extension signatures are really checked against Open VSX's key, not switched off. Done with `node:crypto` instead of `node-ovsx-sign` (not updated since 2024, seven dependencies). |
| 2026-12-26 | Product renamed from **Tenacity OSS** to **Tenacity** (owner decision; replaces the 2026-12-01 names): bundle id `com.continuum.tenacity`, data folders `~/.tenacity*`, user data and keychain entries under "Tenacity". No migration, so older settings and secrets are no longer found. |
| 2026-12-27 | Deleted for good (owner decision): the Node command line program, the component explorer, `platform/github`, and the experimental graphics-card renderer. Installing extensions from a shell would be new work in Rust. |
