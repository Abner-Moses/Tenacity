# Doc changes for group "ipc" (branch claude/fix-ipc)

## docs/WORKAROUNDS.md: append rows (use the next free W numbers)

| W54 | IPC decode depth limit | Upstream `BufferReader` recurses without a limit | `Value::decode` rejects arrays nested deeper than 64 levels (`DecodeError::TooDeep`); real frames nest 2-3 levels. A crafted frame can no longer overflow the stack and abort the main process | `crates/vscode-ipc/src/value.rs` (`MAX_DEPTH`) | done |
| W55 | IPC repeated request id | Upstream overwrites the entry in `activeRequests` and orphans the old request | `ChannelServer::track` aborts the earlier task when an id is reused | `crates/vscode-ipc/src/server.rs` | done |
| W56 | IPC event subscriptions | Upstream subscriptions end with the channel server | Listen tasks hold only the sink, not the `Arc<ChannelServer>`, so dropping the server (window reload or close) aborts them instead of leaking | `crates/vscode-ipc/src/server.rs` (`on_listen`) | done |

## Wire notes (no row needed)

- Error replies (202) leave `stack` out when there is none, like upstream's `stack: undefined` through `JSON.stringify`.
- `ChannelServer::handle` decodes a frame once (header then body) instead of twice.
- Header errors report `malformed header: ...` (`DecodeError::Header`), not "invalid JSON in object".
