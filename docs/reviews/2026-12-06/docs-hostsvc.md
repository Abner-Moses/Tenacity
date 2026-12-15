# Doc changes for group hostsvc (docs/WORKAROUNDS.md)

W29 (nativeHost): in the "macOS-only shortcuts" sentence, after "`openExternal`/`showItemInFolder` via `open`/`open -R`" insert:
" (openExternal accepts only a parsed URL, showItemInFolder only an absolute path); `triggerPaste` sends `paste:` to the first responder through raw libobjc calls (`[NSApp sendAction:to:from:]`, like Edit > Paste); `getWindows` reports `dirty: false` until `setDocumentEdited` is ported; `pbcopy`/`pbpaste` run with `LANG=en_US.UTF-8`; `moveItemToTrash` uses NSFileManager (not Finder)"

W46 (url): append to the description:
" A `tenacity://file/<path>` link opens only after a Yes/No warning with upstream's `shouldBlockOpenable` text; shortcut: it always asks (`security.promptForLocalFileProtocolHandling` is not read and there is no \"Allow opening local paths without asking\" checkbox, which tauri-plugin-dialog lacks)."

Owner hand checks (HANDOFF, after Level 8 packaging): editor context-menu Paste and command-palette Paste insert clipboard text; copy/paste of "é漢😀" from a Finder-launched .app round-trips; Delete to Trash makes no Finder sound and asks for no Automation permission; `open 'tenacity://file/<some folder>'` shows the warning and opens only on Yes.

# docs-hostsvc (fix/hostsvc)

- url.rs: `tenacity://file/...` asks Yes/No before opening (upstream shouldBlockOpenable wording). shortcut: always asks, setting `security.promptForLocalFileProtocolHandling` not read.
- native_host.rs: killProcess rejects pid <= 0 and reports kill errors; pbcopy/pbpaste run with LANG=en_US.UTF-8; moveItemToTrash uses NSFileManager; triggerPaste sends paste: via NSApp; openWindow with only non-file URIs opens nothing; `open` calls pass `--`; showItemInFolder requires an absolute path; getWindows dirty=false shortcut noted.
