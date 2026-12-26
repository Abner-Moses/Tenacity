# Doc changes for group "boot" (branch claude/fix-boot)

## docs/WORKAROUNDS.md: replace the W9 row with

| W9 | `vscode-file://` | Electron's `registerFileProtocol` + `validRoots` | Async Rust handler (file read on the blocking pool, not the main thread) with the same lexical normalization and the same allowed roots as upstream (app root, `~/<dataFolderName>/extensions`, `User/globalStorage`, `User/workspaceStorage`), plus MIME and CORS headers (WKWebView needs them for module scripts and fonts; `Access-Control-Allow-Origin: vscode-file://vscode-app`, not `*`) | `src-tauri/src/protocol.rs`, `src-tauri/src/window_config.rs` (`protocol_roots`) | done |

## Single-instance launch (whichever WORKAROUNDS row covers launch.rs / tenacity.sock): append

The claim is serialized by an flock on `<userData>/tenacity.sock.lock`, so two launches at the same moment can't both take over a stale socket. The lock is held only during the claim (a bound socket already answers `connect`); the kernel drops it if the process dies.

## Also in this branch (no WORKAROUNDS row needed)

`boot_info` reads the environment with `vars_os` (lossy), so a non-Unicode variable can't panic at launch; `vscode:fetchShellEnv` resolves on the blocking pool; `shell_env` stops a hung shell with `libc::kill`; the launch socket read has a 5 s timeout; `tenacity ""` is ignored and argv folders are lexically normalized (`..`, trailing slash).
Not done (low, upstream-equivalent): symlink canonicalization in `protocol::resolve`.
