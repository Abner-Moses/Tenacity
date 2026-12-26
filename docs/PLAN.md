# Plan

Take the VS Code workbench, remove what isn't essential, and replace Electron with a Rust main process on Tauri. macOS
first. Each step was built as a thin working path and then widened, and is done only when its gate passed.

**Where it stands (2026-12-26):** all code is written and works on the Mac it was built on. Three things stand between
here and a release: the last checks only the owner can do, a try on a second Mac, and signing.

| step | what | state |
|---|---|---|
| 1 | Repo, Rust workspace, first window | ✅ done |
| 2 | Toolchain; the workbench compiles and loads in WebKit | ✅ passed 2026-12-01 |
| 3 | Strip: AI, Microsoft cloud, telemetry, remote and the rest ([STRIPPED](STRIPPED.md)) | ✅ passed 2026-12-05 |
| 4 | Name, icon, colours, fonts ([BRANDING](BRANDING.md)) | ✅ done |
| 5 | First usable window: open, edit, save, reopen | ✅ passed 2026-12-05 |
| 6 | The rest of the Mac app: menus, dialogs, recents, unsaved edits, several windows, `tenacity` command, links | ◐ one check left: Escape in a save prompt |
| 7 | Node processes: extensions, extension installs, terminal | ✅ passed 2026-12-26 |
| 8 | Webviews: Markdown preview, extension pages | ✅ passed 2026-12-26 |
| 9 | Python: Ruff, ty, debugging, pytest ([PYTHON](PYTHON.md)) | ✅ passed 2026-12-26 |
| 10 | Updater, switched off until there is a release server | ✅ passed 2026-12-17 |
| 11 | Packaging: `Tenacity.app` and `.dmg`, also built by CI | ◐ needs a clean Mac, and signing |

The code is also being made smaller and easier to change: the first round is merged, the rest is ROADMAP Level 10. What
each feature depends on is in [FEATURES](FEATURES.md).

How each step was checked is in [HAND-CHECKS](HAND-CHECKS.md); the individual tasks are in [ROADMAP](ROADMAP.md).

## Before a signed release

v0.1.0 (2026-12-27) is an unsigned pre-release for early testers.

1. The checks marked `OWNER` in [HAND-CHECKS](HAND-CHECKS.md): Escape in a save prompt, a sign-in that survives a
   restart, and a second Mac without Node or Homebrew.
2. An Apple Developer ID, then signing and notarization. Signing has to come after `scripts/bundle-macos.mjs` copies the
   resources in.
3. (done 2026-12-27) Private vulnerability reporting switched on in the GitHub settings.
4. A check that the name Tenacity is free to use.
5. A last full review and a scan for secrets and personal data ("Finish line" in [CLAUDE.md](../CLAUDE.md)).

## Later (not scheduled)

- Windows. WebView2 is Chromium, so it should need fewer workarounds than macOS.
- A release server, which switches the updater on.
- The terminal backend in Rust (`portable-pty`), if that makes packaging simpler.
- Rust instead of the remaining native Node addons, where that removes a toolchain.
- A `--self-test` mode, so CI can drive the app and save screenshots.
