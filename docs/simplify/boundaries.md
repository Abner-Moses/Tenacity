# Where the systems meet

Each meeting point has one owner of the contract: the side whose shape the other side must follow. By project decision
(`docs/DECISIONS.md`) names and shapes on the IPC channels stay the same as upstream VS Code.

| Meeting point | How they talk | Who owns the contract | State |
|---|---|---|---|
| Window (TypeScript) ↔ Rust main process | binary messages over Tauri IPC, `src-tauri/src/ipc.rs` | the TypeScript service interfaces | right shape; dead methods, BOUND-3 and BOUND-4 |
| Window ↔ preload script | `window.vscode` | `src/vs/base/parts/sandbox/` | right; leftovers, BOUND-2 |
| Rust → window start configuration | one JSON object, `src-tauri/src/window_config.rs` | `INativeWindowConfiguration` in TypeScript | AI leftovers, BOUND-5 |
| Rust ↔ shared process (extension install) | Unix socket posing as a message port | `src-tauri/src/services/message_port.rs` and `ipc.tenacityPort.ts` | right shape |
| Window ↔ extension host | Unix socket, bytes passed through by Rust | upstream's extension host protocol | right shape |
| Rust ↔ terminal process (pty host) | Node's own child-process IPC, JSON lines with base64 inside | Node | odd one out, BOUND-1 |
| Window ↔ webview content | local HTTP server in Rust, `src-tauri/src/webview_server.rs` | upstream's webview page | right shape |
| Built-in extensions ↔ workbench | the public `vscode` API | `src/vscode-dts` | see [extension-api](extension-api.md) |

## Findings

### BOUND-1: The terminal process speaks a different protocol from the other two Node processes

`src-tauri/src/services/pty_host.rs:90-153`, `:158-162`, `:205`, `:231`, `src/vs/platform/terminal/node/ptyHostMain.ts:57-64`,
`:93-109` · ours · about -80 lines, and one block of unsafe code · risk: medium

- **Now:** Rust imitates Node's private child-process protocol: it makes a socket pair, copies one end to file number 3
  in the child, and sends each message as base64 text inside a JSON line. An outbox holds messages until the child is ready.
- **Why it is too much:** the shared process already uses a simpler way that we wrote ourselves: a Unix socket with
  length-prefixed bytes (`src-tauri/src/services/shared_process.rs:107-112`). `ptyHostMain.ts:60-61` can already use it;
  that branch is never taken today.
- **Simpler:** start the pty host like the shared process, with `VSCODE_TENACITY_PARENT_PORT` set. Then `spawn_node`'s
  unsafe part, the JSON lines, base64 and the outbox go away. In `ptyHostMain.ts` drop the `ChildProcessServer` branch and
  make the profile-detection block (`:93-109`) unconditional; today it only runs when the new way is *not* used.
- **Callers and risk:** every terminal goes through this. Keep the crash restart (at most 5) and `shutdownAll`. Update W13
  and W48 in `docs/WORKAROUNDS.md`. IPC-2 in `ipc.md` and NODE-4 in `node-processes.md` touch the same file: do BOUND-1 first.
- **Check:** `cargo test --workspace`; open a terminal, `yes | head -100000`, split it, kill the pty host process and see
  it restart, quit with a running command.

### BOUND-2: An empty environment and an unused argument travel on every start

`src-tauri/src/window_config.rs:148`, `preload/preload.js:81`, `:111`, `:120-124`, `src-tauri/src/ipc.rs:249` · ours ·
about -5 lines · risk: low

- **Now:** Rust always sends `"userEnv": {}`. The preload merges that empty object into the environment in two places.
  The preload also sends `args` with each `vscode_invoke`, which the Rust command has no parameter for.
- **Simpler:** in `preload.js`, `resolveShellEnv` returns `{ ...boot.env, ...shellEnv }` and the `Object.assign` goes.
  Drop `args` from the invoke call. Leave the `userEnv` key in the JSON: the TypeScript type requires it.
- **Check:** `node --check preload/preload.js`; start the app and run `env` in a terminal.

### BOUND-3: 24 `nativeHost` methods that nobody calls

`src/vs/platform/native/common/native.ts:314`, `:334`, `:347-356`, `:402`, `:409-451`, `:460`, `:473`, `:526-531`,
`:552-554`, and `src-tauri/src/services/native_host.rs:333`, `:356`, `:361`, `:405` · mostly inherited · about -150 lines ·
risk: low

- **Now:** `nativeHost` is the channel for "ask the operating system". 20 methods in its interface have neither a caller
  nor a Rust side (screen capture, zip files, window opacity, badge and so on, used by the removed AI features). Four have
  a Rust side but no caller: `killProcess`, `moveItemToTrash`, `setBackgroundThrottling`, `hasWSLFeatureInstalled`.
- **Why it matters:** `killProcess` and `moveItemToTrash` give any code in the window a way to signal processes and trash
  any path. Less surface is safer.
- **Simpler:** delete the 20 from the interface with the types only they use, and the four on both sides. The `trash`
  crate stays: `src-tauri/src/services/files.rs` uses it.
- **Callers and risk:** the interface is a list of upstream names; removing entries makes upstream merges touch this file.
  Worth it, because the file is the contract Rust must fulfil.
- **Check:** `pnpm run typecheck-client`, `cargo test --workspace`.

### BOUND-4: Commands and features that always fail because Rust has no method for them

inherited · about -330 lines for the Electron-only part · risk: low

- **Now:** 25 `nativeHost` methods have a caller but no Rust side. They fail with `NotImplemented`. `docs/WORKAROUNDS.md`
  W29 records the general rule, not which user features break:
  | What the user sees | Where |
  |---|---|
  | "Save as Admin" fails | `src/vs/workbench/services/files/electron-browser/elevatedFileService.ts:53` |
  | "Start Tracing", "Heap Tracing", "Stop Tracing", "Show Content Tracing", "Show GPU Info" do nothing or fail | `src/vs/workbench/electron-browser/desktop.contribution.ts:119-123` |
  | System notifications fall back or fail | `src/vs/workbench/services/host/electron-browser/nativeHostService.ts:257` |
  | Copying and pasting images through the clipboard service fails | `src/vs/workbench/services/clipboard/electron-browser/clipboardService.ts:31` |
  | "Keep awake" requests from extensions fail | `src/vs/workbench/services/power/electron-browser/powerService.ts:61` |
  | Window tab commands (only shown when `window.nativeTabs` is on) | `src/vs/workbench/electron-browser/desktop.contribution.ts:97-103` |
- **Simpler:** tracing and GPU info show Chromium's own pages, which WKWebView does not have: delete those five actions
  (`src/vs/workbench/electron-browser/actions/developerActions.ts:109-260`) and their methods. The window tab commands
  can go with their setting. The other four are missing features, not extra code: port them or list them in `docs/USING.md`.
- **Check:** the command palette no longer offers them.

### BOUND-5: Four AI folders in every user profile

`src-tauri/src/window_config.rs:127`, `:130-132`, `src/vs/platform/userDataProfile/common/userDataProfile.ts:55-59`,
`:80-84`, `:160-164`, `:185-189`, `src/vs/workbench/services/configuration/browser/configuration.ts:183`, `:198`, `:209-210`,
`src/vs/workbench/services/configuration/common/configurationEditing.ts:633` · both sides ours to change · about -35 lines ·
risk: low

- **Now:** Rust sends `promptsHome`, `mcpResource`, `languageModelsResource` and `agentPluginsHome`, because the
  TypeScript check rejects a profile without them. Only `mcpResource` is ever read: the settings service still loads and
  watches `mcp.json` for the removed MCP feature.
- **Simpler:** remove all four from both sides in one commit, with the profile flags `prompts`, `mcp` and
  `languageModels`, and the MCP branches in the settings files.
- **Callers and risk:** both sides must change together, or the window rejects its start configuration. Profiles saved
  earlier have extra keys, which are ignored. The remote environment type also carries `mcpResource`
  (`src/vs/platform/remote/common/remoteAgentEnvironment.ts:18`): remove it there too.
- **Check:** the four gates; start the app, create a profile, change a setting.

### BOUND-6: The update channel carries three test and Microsoft-only calls, and a server half nobody starts

`src-tauri/src/services/update.rs:166`, `src/vs/platform/update/common/update.ts:165-167`,
`src/vs/platform/update/common/updateIpc.ts:11-35`, `:80-89` · inherited, plus one line of ours · about -50 lines · risk: low

- **Now:** `_applySpecificUpdate`, `setInternalOrg` and `setEarlyStagingDefault` are passed along by every layer, have no
  caller, and Rust ignores them. `UpdateChannel` is the server half of the channel; Rust is the server now.
- **Simpler:** delete the three methods in each layer and the `UpdateChannel` class. Keep `applyUpdate` and
  `isLatestVersion`: they have callers.
- **Check:** `pnpm run typecheck-client`, `cargo test --workspace`.

## Not a problem

- The start configuration also sends `sqmId`, `devDeviceId`, `isPortable`, `perfMarks` and `loggers` with fixed values.
  TypeScript reads them (extension host start data, startup timings), so they stay.
- The Unix socket posing as a message port looks heavy, but WKWebView and plain Node share no other direct channel.
