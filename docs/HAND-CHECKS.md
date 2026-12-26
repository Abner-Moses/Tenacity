# Hand checks (GUI gates)

The single list of checks on the running app; ROADMAP gates (3.11, 4.6, 5.2, 6.3, 8.2/8.3) and HANDOFF
point here. An agent runs them with screen control (skill `computer-use`); a person runs the ones marked
OWNER. Each line ends with its latest result: `PASS`, `PARTLY`, `FAIL: <what was seen>`, `NOT RUN` or `OWNER`.
A failing line becomes a fix task.

Screen control, learned 2026-12-26:
- Test the built app (part C bundle): some failures exist only there (missing packages, App Transport Security).
- Background typing (`app_type`) drops characters in the editor: type with the full-screen tools. The app menu
  works in the background; use Tenacity > Quit instead of Cmd+Q.
- Nobody may touch the Mac during a dialog check: a stray Return answers the dialog with its default button.
- Rebuild the bundle: `node scripts/stage-resources.mjs && node scripts/bundle-macos.mjs`. Start it with its log:
  `open -a "<repo>/target/release/bundle/macos/Tenacity.app" --stderr <log> <folder>`.

- Full-screen control can drop on a Dock icon: move in small steps and release at once (a longer hover opens the
  window overview instead).

Round of 2026-12-26 (built app): complete. Only the `OWNER` lines are left (Escape in A1.4, B2.2, C4).

Second round of 2026-12-26 (built app after the simplify round), only the lines the changes could reach: **PASS**
A1.1, A1.5, A1.6, A2.1, A2.12, A3.1 (trust and git), A3.2 (200,000 lines, history back after a restart), A3.4, A3.5, A4.1,
text search, gallery search, quit with a terminal or a question open, launch without a flash. It found two older bugs, both
fixed: the built app had no syntax highlighting, and saved tabs did not come back. **NOT RUN** in this round: installing an
extension, debugging, the Testing view, save dialogs, Dock drops, the installed `tenacity` shell command.

Third round, 2026-12-27 (built app after ROADMAP 10.2-10.7). The git, merge conflict, Markdown, TypeScript, HTML and JSON
extensions start without errors in their logs. On screen:
1. Scroll and select in a 2,100-line file; minimap, overview ruler, line numbers and bracket guides look right. **PASS**
2. A diff shows its changes; word suggestions appear (the editor worker). **PASS**. Links are underlined; opening one: **NOT RUN**.
3. TypeScript: errors show; "Extract to function" opens the rename box; Organize Imports works. **PASS**
4. Git: stage, commit, discard. Merge conflict: "Accept Current Change". **PASS**
5. Markdown preview opens. **PASS**. An untitled file gets its language detected: failed, fixed (ROADMAP 10.10), **PASS**.
6. Matching letters are highlighted in the command palette; Peek References opens. **PASS**
7. A marketplace extension with its own account can sign in, and its account menu works. **OWNER** (needs an account)

Fourth round, 2026-12-27 (built app after ROADMAP 10.8 and 10.10): text, rulers, minimap, overview ruler, bracket guides, a click
past the end of a line, scrolling, selecting, language detection, no errors in the logs. **PASS**

An editor stays empty while its window is fully covered: WebKit pauses drawing. Bring the window to the front to check it.

To keep a check away from your own data, start the binary with a scratch `HOME` and `VSCODE_APPDATA`: recent and trusted
folders live in `~/.tenacity-shared`, outside the profile.

## Setup (once per round)

```bash
export PATH="/opt/homebrew/opt/node@24/bin:$PATH" ELECTRON_SKIP_BINARY_DOWNLOAD=1
cd <the worktree HANDOFF "Now" names>
pnpm run compile && cargo build -p tenacity
node scripts/fetch-python-tools.mjs            # Ruff + ty, needed for A3.5 and part B
```
Run the app as `./target/debug/tenacity <folder> 2> ~/tenacity.log &` (called `T` below). Quit it fully
(Cmd+Q) between sections. After each section, `grep "\[renderer\]" ~/tenacity.log | head` should be
empty or only show lines you can explain; paste the first odd line into a FAIL note.

Scratch folders: `mkdir -p ~/tc/a ~/tc/b && printf 'one\ntwo\nthree\n' > ~/tc/a/x.txt && echo world > ~/tc/b/y.txt`.

## Part A: available now

### A1. Basics (ROADMAP 3.11)
1. Every menu (File, Edit, Selection, View, Go, Run, Terminal, Window, Help) shows in the macOS menu bar; Cmd+P opens Quick Open. **PASS**
2. File > Open File…, Open Folder… and Save As… show native macOS dialogs. **PASS**
3. File > Open Recent lists folders opened before, also after quitting and starting again. **PASS**
4. Edit x.txt without saving, Cmd+Q: the app asks to save. **PASS: by default quit does not ask, it keeps the edit as a backup (hot exit, see 5); with `files.hotExit: off` it asks. Cancel and Cmd+. keep the edit and the file, Don't Save discards it. Escape: OWNER, press it by hand (screen control can't send Escape: Finder's own dialogs ignore it too)**
5. With `~/tc/a` open and x.txt edited but unsaved, quit (if it asks, that's A1.4; hot exit may keep the edit instead), then start `T` with no folder: the folder, the editor and the unsaved edit come back. **PASS (failed first: nothing was reopened; fixed 2026-12-26, W51)**
6. While the app runs, `./target/debug/tenacity ~/tc/b` in a terminal opens that folder in the running app. **PASS (built app)**

### A2. Several windows (ROADMAP 3.10, 3.12)
1. File > New Window opens an empty window; open `~/tc/b` there; Developer: Reload Window in each keeps each window's folder. **PASS (Reload Window done in the folder window only)**
2. `T ~/tc/a` focuses the window that has it; `T ~/tc/b` (when not open) opens a new window. Drop a folder on the Dock icon: a new window. **PASS (a folder opened by macOS got another identity than the same folder from the command line, so its unsaved edits and tabs were missing; fixed 2026-12-26)**
3. File > Close Folder empties only the window you used. **PASS**
4. Unsaved edits in two windows, Cmd+Q: each window asks in turn; Cancel in either keeps both open. **PASS with `files.hotExit: off` (Cancel tried in the second window); by default both edits go to backups without asking**
5. Close a background window that has an unsaved edit: only it asks. **PASS**
6. Close the last window: the app stays in the Dock; clicking the Dock icon opens an empty window. With no window: Cmd+W and Cmd+S do nothing; File > New Window and File > Open Recent > a folder open a window. **PASS (failed first: New Window did nothing with no window open; fixed 2026-12-26)**
7. The menu bar follows the focused window; maximize and full screen affect only that window. **PASS (failed first: the window could not be dragged or zoomed by its title bar; fixed 2026-12-26, W80)**
8. Create and delete a file in the open folder from Finder: the Explorer updates by itself. **PASS (created and deleted from the shell)**
9. Ctrl+`: a shell starts and typing echoes; the profile dropdown lists zsh and bash; Developer: Restart Pty Host works. **PASS**
10. Dock icon > Quit with an unsaved editor: the app asks to save. (If not, look for `applicationShouldTerminate` in the log.) **PASS with `files.hotExit: off` (sent the quit event the Dock sends; the Dock menu itself can't be seen or clicked with screen control)**
11. Two windows: hide a view in one (e.g. the Outline); the other follows without a reload. **PASS**
12. `touch /tmp/x.txt && open 'tenacity://file/tmp/x.txt'`: a Yes/No warning appears before the file opens. **PASS (the warning was a detached system dialog; attached to the window 2026-12-26). `open` may start another registered copy of the app: use `open -a <app> <url>`**
13. Editor right-click > Paste, and Command Palette > Paste, insert the clipboard. **PASS (WebKit's own "Reload" menu opened on top of ours in the Explorer; fixed 2026-12-26, W79)**

### A3. Extensions and tools (ROADMAP 4.6)
1. `cd ~/tc/a && git init`. Remove the folder from Workspaces: Manage Workspace Trust, then `T ~/tc/a`: the trust prompt appears. After Trust: the Source Control view shows git, and in a `.ts` file hover and Go to Definition work (TypeScript). **PASS**
2. Ctrl+` runs a shell and typing echoes. **PASS**
3. Extensions view: search Open VSX (e.g. "prettier") and install one: it installs and shows as enabled. **PASS (Prettier 12.4.0: signature check "Success", installed, enabled and activated)**
4. `T -g ~/tc/a/x.txt:2`: the cursor lands on line 2. **PASS**
5. A `.py` file containing `x: int = "s"`: ty's type error shows in the editor and in Problems. **PASS**
6. Right-click a folder in the Explorer > Open in External Terminal: Terminal.app opens there. **PASS (with Cmd+Shift+C, "Open New External Terminal"; the Explorer entry shows only with `terminal.explorerKind` `external` or `both`)**
7. With trust on, `T ~/tc/a/x.txt` (a file, no folder) opens the file. **PASS (with `open -a <app> <file>`, after the "untrusted files" prompt)**

### A4. Webviews (ROADMAP 5.2)
1. Open a `.md` file, Cmd+Shift+V: the Markdown preview renders (headings, a code block, an image). **PASS (opened with the toolbar button; W78)**
2. Extensions view: click an installed extension: its details page renders the README. **PASS (installed and not installed)**
3. Command Palette > "Show Release Notes": the page renders, or shows a clear "not available" message (no blank editor). **PASS: the command does not exist, so there is no blank editor**

### A5. Editor basics
1. In the built app, open a `.js` file: keywords, strings and comments have different colours. **PASS (failed first: all text was one colour; fixed 2026-12-26)**
2. Open two files, quit, start again: both tabs come back. The same after Developer: Reload Window, and the terminal keeps its shell. **PASS (failed first: only unsaved files came back; fixed 2026-12-26)**

## Part B: Python, updates and keychain

### B1. Python (ROADMAP 6.3; the criteria are docs/PYTHON.md "Acceptance test")
Setup: `cd ~/tc && uv init py && cd py && uv add pytest debugpy`. Add `test_x.py` with one passing test, one failing test and a test class; add `bad.py` with `import os` (unused) and `x: int = "s"`. Then `T ~/tc/py`.
1. Problems shows a Ruff diagnostic (unused import) and a ty type error. **PASS**
2. Turn on `"editor.formatOnSave": true`, break the spacing in a file, save: Ruff rewrites it. **PASS**
3. Go to Definition on `os` opens the stdlib `os.py`. **PASS**
4. Set a breakpoint in `main.py`, press F5: it stops there and the Variables view shows locals. **PASS (failed first: no debug session could start; and a missing debugpy blocked every later start until its message was closed. Both fixed 2026-12-26)**
5. The Testing view lists `test_x.py` > class > tests; Run All: green and red as expected, and the failing test shows its message. **PASS (failed first: no test was ever listed; fixed 2026-12-26)**
6. `uv venv .venv2`, then Python: Select Interpreter > `.venv2`: ty's diagnostics update (e.g. an import that only `.venv` has turns into an error). **PASS (failed first: only `.venv` and `venv` were offered; fixed 2026-12-26)**
7. Editor title ▶ "Run Python File" on `main.py`: a terminal named "Python" runs it and the output stays visible; run it again: the same terminal is reused. **PASS**

### B2. Updates and keychain (ROADMAP 7.1, 3.6)
1. Command Palette > "Check for Updates…" is absent or reports updates as disabled; no error dialog (no update URL is configured yet). **PASS (absent)**
2. Sign in to something that stores a secret (e.g. an Open VSX extension that uses GitHub sign-in), quit, start again: you're still signed in. macOS asks for Keychain access to "Tenacity Dev Safe Storage" (dev build) once after every rebuild, because each build has a new ad-hoc signature: Always Allow. The built app uses "Tenacity Safe Storage". **OWNER: needs a real sign-in and the Keychain prompt**

## Part C: the built app (ROADMAP 8.2/8.3, 3.8, 3.9)
Use the `.dmg` HANDOFF names. Drag the app to /Applications. It isn't signed yet: if macOS blocks it, open it once, then System Settings > Privacy & Security > Open Anyway.
1. The app opens with the Tenacity icon and name and opens a folder; git, TypeScript and Python work as in A3 and B1. **PASS (git was checked in an earlier build)**
2. `open 'tenacity://file/tmp/x.txt'` reaches the app (the warning, then the file opens). **PASS (see A2.12)**
3. Drop a file on the Dock icon: it opens in the app. **PASS**
4. On a second Mac without Node or Homebrew (if you have one): the app starts, and the terminal and extensions work. **OWNER: needs a second Mac**
