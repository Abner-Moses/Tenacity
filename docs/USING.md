# Using Tenacity

For people who run the app. To build it, see [Developing](DEVELOPING.md).

## Install

Tenacity needs a Mac with macOS 12 or newer. Downloads are for Apple silicon; on an Intel Mac,
[build it](DEVELOPING.md#build-the-app).

1. Download `Tenacity.dmg` from the [releases page](https://github.com/Abner-Moses/Tenacity/releases),
   open it and drag Tenacity into Applications.
2. Open it. The app isn't signed by Apple yet, so macOS blocks a downloaded copy the first time. If you
   trust where it came from, go to **System Settings > Privacy & Security** and choose **Open Anyway**.

There are no automatic updates yet. To update, replace the app; your settings and extensions stay.

## Open files and folders

- **File > Open…**, **Open Folder…** or **Open Recent**.
- Drop a file or folder on the Dock icon, or use **Open With** in Finder. A folder gets its own window; a
  file opens in the current one.
- From a terminal: run **Shell Command: Install 'tenacity' command in PATH** from the Command Palette
  (Cmd+Shift+P) once, then:

  ```bash
  tenacity ~/project            # open a folder, or go to the window that has it
  tenacity -g src/app.ts:12:3   # open a file at line 12, column 3
  ```

  `--goto` (`-g`) is the only option; others are ignored.

The first time you open a folder it is in Restricted Mode. Trust it to turn on the terminal, tasks,
debugging and the language servers. Only trust folders whose code you would run.

Folders that were open when you quit come back at the next start, with their tabs and unsaved edits. To be asked
about unsaved edits when you quit, set `"files.hotExit": "off"`.

## Languages

| language | built in |
|---|---|
| Python | linting, formatting, types, debugging and tests ([details](PYTHON.md)) |
| TypeScript, JavaScript, HTML, CSS, JSON, Markdown, PHP | language features |
| Rust, C and C++ | through `rust-analyzer` and `clangd`, which you install yourself |
| most others | syntax highlighting |

**Python:** choose the environment with **Python: Select Interpreter**. The ▶ button in the editor title
runs the file, F5 debugs it, and the Testing view lists pytest tests. Tenacity offers to install `debugpy`
when it's missing.

## Extensions

The Extensions view installs from [Open VSX](https://open-vsx.org), not from Microsoft's Marketplace, so
some extensions aren't there. Extensions that need Copilot, Microsoft sign-in services or remote
development don't work.

## Where things are stored

| what | where |
|---|---|
| settings, keybindings, unsaved edits | `~/Library/Application Support/Tenacity` |
| logs | `logs` in that folder |
| extensions | `~/.tenacity/extensions` |
| recent and trusted folders | `~/.tenacity-shared` |
| secrets from extensions | macOS Keychain, "Tenacity Safe Storage" |

To remove Tenacity completely, delete the app, `~/Library/Application Support/Tenacity`, `~/.tenacity`,
`~/.tenacity-shared` and the Keychain entry.

## Known limits

- Windows reopen at their default size and position, and empty windows don't reopen.
- A window can't see the path of a file dropped on it from Finder: drop it on the Dock icon instead.
- With no window open, only New Window, New Text File and Open Recent work in the File menu.
- Double-clicking the title bar always zooms, even if macOS is set to minimize.

The full list, with reasons, is in [`WORKAROUNDS.md`](WORKAROUNDS.md).

## When something goes wrong

| what you see | try |
|---|---|
| no terminal, debugging or errors in a folder | the folder is in Restricted Mode: **Workspaces: Manage Workspace Trust** |
| Python imports marked as missing | choose the right environment with **Python: Select Interpreter** |
| Rust or C++ has only colours | install `rust-analyzer` (`rustup component add rust-analyzer`) or `clangd`, then run "Restart Server" from the Command Palette |
| an extension isn't found | it may not be on Open VSX. **Extensions: Install from VSIX…** installs a file; its signature isn't checked, so be sure of the source |
| the window misbehaves | **Developer: Reload Window**; your unsaved edits are kept |
| macOS asks for access to "Tenacity Safe Storage" | that is the key for extension secrets, such as sign-ins; allow it to stay signed in |

## Reporting a problem

Open an issue with the app version, your macOS version, the steps, and the newest folder in `logs`. Read
the logs first: they can contain file paths. Report security problems as described in
[`SECURITY.md`](../SECURITY.md).
