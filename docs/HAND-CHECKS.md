# Hand checks (project owner)

Checks that only a person can run: scripted keystrokes and clicks don't reach the webview. This file is
the single list; ROADMAP gates (3.11, 4.6, 5.2, 6.3, 8.2/8.3) and HANDOFF point here. Write `PASS`, or
`FAIL: <what you saw>`, after each line, commit, and tell the agent. A failing line becomes a fix task.

## Setup (once per round)

```bash
export PATH="/opt/homebrew/opt/node@24/bin:$PATH" ELECTRON_SKIP_BINARY_DOWNLOAD=1
cd <checkout of the branch HANDOFF names under "Hand checks">
pnpm run compile && cargo build -p tenacity
node scripts/fetch-python-tools.mjs            # Ruff + ty, needed for A3.5 and part B
```
Run the app as `./target/debug/tenacity <folder> 2> ~/tenacity.log &` (called `T` below). Quit it fully
(Cmd+Q) between sections. After each section, `grep "\[renderer\]" ~/tenacity.log | head` should be
empty or only show lines you can explain; paste the first odd line into a FAIL note.

Scratch folders: `mkdir -p ~/tc/a ~/tc/b && printf 'one\ntwo\nthree\n' > ~/tc/a/x.txt && echo world > ~/tc/b/y.txt`.

## Part A: available now

### A1. Basics (ROADMAP 3.11)
1. Every menu (File, Edit, Selection, View, Go, Run, Terminal, Window, Help) shows in the macOS menu bar; Cmd+P opens Quick Open.
2. File > Open File…, Open Folder… and Save As… show native macOS dialogs.
3. File > Open Recent lists folders opened before, also after quitting and starting again.
4. Edit x.txt without saving, Cmd+Q: the app asks to save.
5. With `~/tc/a` open and x.txt edited but unsaved, quit (if it asks, that's A1.4; hot exit may keep the edit instead), then start `T` with no folder: the folder, the editor and the unsaved edit come back.
6. While the app runs, `./target/debug/tenacity ~/tc/b` in a terminal opens that folder in the running app.

### A2. Several windows (ROADMAP 3.10, 3.12)
1. File > New Window opens an empty window; open `~/tc/b` there; Developer: Reload Window in each keeps each window's folder.
2. `T ~/tc/a` focuses the window that has it; `T ~/tc/b` (when not open) opens a new window. Drop a folder on the Dock icon: a new window.
3. File > Close Folder empties only the window you used.
4. Unsaved edits in two windows, Cmd+Q: each window asks in turn; Cancel in either keeps both open.
5. Close a background window that has an unsaved edit: only it asks.
6. Close the last window: the app stays in the Dock; clicking the Dock icon opens an empty window. With no window: Cmd+W and Cmd+S do nothing; File > New Window and File > Open Recent > a folder open a window.
7. The menu bar follows the focused window; maximize and full screen affect only that window.
8. Create and delete a file in the open folder from Finder: the Explorer updates by itself.
9. Ctrl+`: a shell starts and typing echoes; the profile dropdown lists zsh and bash; Developer: Restart Pty Host works.
10. Dock icon > Quit with an unsaved editor: the app asks to save. (If not, look for `applicationShouldTerminate` in the log.)
11. Two windows: hide a view in one (e.g. the Outline); the other follows without a reload.
12. `touch /tmp/x.txt && open 'tenacity://file/tmp/x.txt'`: a Yes/No warning appears before the file opens.
13. Editor right-click > Paste, and Command Palette > Paste, insert the clipboard.

### A3. Extensions and tools (ROADMAP 4.6)
1. `cd ~/tc/a && git init`. Remove the folder from Workspaces: Manage Workspace Trust, then `T ~/tc/a`: the trust prompt appears. After Trust: the Source Control view shows git, and in a `.ts` file hover and Go to Definition work (TypeScript).
2. Ctrl+` runs a shell and typing echoes.
3. Extensions view: search Open VSX (e.g. "prettier") and install one: it installs and shows as enabled.
4. `T -g ~/tc/a/x.txt:2`: the cursor lands on line 2.
5. A `.py` file containing `x: int = "s"`: ty's type error shows in the editor and in Problems.
6. Right-click a folder in the Explorer > Open in External Terminal: Terminal.app opens there.
7. With trust on, `T ~/tc/a/x.txt` (a file, no folder) opens the file.

### A4. Webviews (ROADMAP 5.2)
1. Open a `.md` file, Cmd+Shift+V: the Markdown preview renders (headings, a code block, an image).
2. Extensions view: click an installed extension: its details page renders the README.
3. Command Palette > "Show Release Notes": the page renders, or shows a clear "not available" message (no blank editor).

## Part B: Python, updates and keychain

### B1. Python (ROADMAP 6.3; the criteria are docs/PYTHON.md "Acceptance test")
Setup: `cd ~/tc && uv init py && cd py && uv add pytest debugpy`. Add `test_x.py` with one passing test, one failing test and a test class; add `bad.py` with `import os` (unused) and `x: int = "s"`. Then `T ~/tc/py`.
1. Problems shows a Ruff diagnostic (unused import) and a ty type error.
2. Turn on `"editor.formatOnSave": true`, break the spacing in a file, save: Ruff rewrites it.
3. Go to Definition on `os` opens the stdlib `os.py`.
4. Set a breakpoint in `main.py`, press F5: it stops there and the Variables view shows locals.
5. The Testing view lists `test_x.py` > class > tests; Run All: green and red as expected, and the failing test shows its message.
6. `uv venv .venv2`, then Python: Select Interpreter > `.venv2`: ty's diagnostics update (e.g. an import that only `.venv` has turns into an error).
7. Editor title ▶ "Run Python File" on `main.py`: a terminal named "Python" runs it and the output stays visible; run it again: the same terminal is reused.

### B2. Updates and keychain (ROADMAP 7.1, 3.6)
1. Command Palette > "Check for Updates…" is absent or reports updates as disabled; no error dialog (no update URL is configured yet).
2. Sign in to something that stores a secret (e.g. an Open VSX extension that uses GitHub sign-in), quit, start again: you're still signed in. macOS asks for Keychain access to "Tenacity OSS Dev Safe Storage" (dev build) once after every rebuild, because each build has a new ad-hoc signature: Always Allow. The built app uses "Tenacity OSS Safe Storage".

## Part C: the built app (ROADMAP 8.2/8.3, 3.8, 3.9)
Use the `.dmg` HANDOFF names. Drag the app to /Applications. It isn't signed yet: if macOS blocks it, open it once, then System Settings > Privacy & Security > Open Anyway.
1. The app opens with the Tenacity icon and name and opens a folder; git, TypeScript and Python work as in A3 and B1.
2. `open 'tenacity://file/tmp/x.txt'` reaches the app (the warning, then the file opens).
3. Drop a file on the Dock icon: it opens in the app.
4. On a second Mac without Node or Homebrew (if you have one): the app starts, and the terminal and extensions work.
