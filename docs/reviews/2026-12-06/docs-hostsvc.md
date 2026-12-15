# docs-hostsvc (fix/hostsvc)

- url.rs: `tenacity://file/...` asks Yes/No before opening (upstream shouldBlockOpenable wording). shortcut: always asks, setting `security.promptForLocalFileProtocolHandling` not read.
- native_host.rs: killProcess rejects pid <= 0 and reports kill errors; pbcopy/pbpaste run with LANG=en_US.UTF-8; moveItemToTrash uses NSFileManager; triggerPaste sends paste: via NSApp; openWindow with only non-file URIs opens nothing; `open` calls pass `--`; showItemInFolder requires an absolute path; getWindows dirty=false shortcut noted.
