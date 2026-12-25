# Security policy

## Reporting a vulnerability

Use GitHub's private vulnerability reporting: open the repository's **Security** tab and choose
**Report a vulnerability**. Please don't open a public issue. Include the version or commit, the steps
to reproduce and the impact.

## Supported versions

Tenacity OSS is at an early stage. Only the latest version is supported.

## In scope

- IPC between the window and the Rust main process
- the `vscode-file://` protocol
- `tenacity://` URLs
- the loopback server used for webviews
- the updater

If the problem also happens in upstream VS Code, report it to Microsoft through
[their security process](https://github.com/microsoft/vscode/security/policy).
