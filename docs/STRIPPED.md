# Strip checklist

The goal is a stripped, essential IDE: no AI, no Microsoft cloud services, none of the
extras listed below. **Remove = delete code**, then fix every compile error by deleting the code
that depended on it (see CLAUDE.md rule 3). Tick items as they land, with the commit.

Gate after **each group**: `pnpm run compile`, `pnpm run valid-layers-check`, and the unit tests
for the touched areas all pass. Paths are relative to `src/vs/` unless they start with
`extensions/` or `/`.

**Method that works on this codebase:** the features are registered in
`workbench/workbench.common.main.ts`, `workbench/workbench.desktop.main.ts` and
`code/electron-main/app.ts`. Remove a feature's import lines there first, delete its folders,
then run `pnpm run typecheck-client` and work through the errors. Most of the coupling to chat
(~170 importing files) is small call sites: a context key, a menu entry, a "send to chat" action.

## Already done
- [x] Microsoft repo tooling: `/.github` (22 workflows, Copilot instructions/agents/skills),
      `/.agents`, `/AGENTS.md`, `/.mcp.json`, `/.config` (1ES pipelines), `/.devcontainer`,
      `/.mention-bot`, `/.mailmap`, `/.git-blame-ignore-revs`, `/.lsifrc.json`, `/SECURITY.md`,
      `/CONTRIBUTING.md`.
- [x] `product.json`: AI keys (`defaultChatAgent`, `trustedExtensionAuthAccess`, voice, agents,
      onboarding), remote-server/tunnel keys, Microsoft CDN/artifact feeds. Gallery → Open VSX.
- [x] Two Copilot simulation-test LFS fixtures were never imported (their LFS objects aren't
      available from a source snapshot). They go away with `extensions/copilot`.

## 1. AI (all of it)
- [x] `extensions/copilot`, `/copilot_shim`, and in `/package.json` the `compile-copilot`,
      `watch-copilot*`, `copilot:*` and `agent-host:*` scripts. Remove `compile-copilot` from
      `compile`, and the Copilot bits in `/build/gulpfile.extensions.ts`, `/build/gulpfile.reh.ts`,
      `/build/gulpfile.hygiene.ts`, `/build/lib/copilot.ts`, `/build/agentHost/`, `/pnpm-workspace.yaml`.
- [x] Agents window: `sessions/` (whole folder), its HTML entry in
      `platform/windows/electron-main/windowImpl.ts`, agents profile in `windowsMainService.ts`,
      `platform/windows/electron-main/agentsWindow.ts`, agent protocol links in `code/electron-main/app.ts`.
      Left: the `isSessionsWindow` flag/`IsSessionsWindowContext` (~290 dead refs, always false now), `isAgentsWindowProfile`
      in `platform/userDataProfile/common/userDataProfile.ts`, `agentSessionsWorkspace` in `platform/environment`, `--agent-plugins-dir`/`--agents-*` CLI args.
- [x] Agent host: `platform/agentHost`, `platform/agentPlugins`, `workbench/services/agentHost`,
      `workbench/services/agentsMode`, `workbench/services/agentEditorComments`.
- [x] Chat and friends: `workbench/contrib/{chat,sessions,sessionChanges,chatWindow,inlineChat,mcp,canvases,imageCarousel,agentsVoice,speech,remoteCodingAgents,onboarding,welcomeOnboarding,inlineCompletions}`,
      `workbench/services/{chat,mcp,aiSettingsSearch,inlineCompletions,localTranscription,sessions}`,
      `platform/{chat,mcp,localTranscription,onboarding}`,
      `workbench/contrib/terminalContrib/{chat,chatAgentTools}`.
      Kept `workbench/contrib/inlineCompletions` (schema + renameSymbolTracker serve the core editor ghost text); its Copilot status-bar item was deleted.
      Left: `Parts.CHAT_PART` layout plumbing in `workbench/browser/layout.ts` (+ layout tests, navigationActions, contextkeys) is dead code; `accessibility.chat.*` settings in `accessibilityConfiguration.ts`.
- [x] Extension API: in `workbench/api/common/extHost.api.impl.ts` keep the `chat`, `lm`,
      `mcp`-related namespaces as **inert** objects (no models, no participants, registrations
      return no-op disposables). Delete their `extHost*`/`mainThread*` implementation files.
- [x] `extensions/prompt-basics`, `extensions/mermaid-markdown-features` (chat Mermaid rendering).
- [x] Settings: remove `chat.*` and AI settings. `chat.disableAIFeatures` goes away with them.

## 2. Microsoft cloud services
- [x] Settings Sync: `platform/userDataSync`, `workbench/services/userDataSync`, `workbench/contrib/userDataSync`.
- [x] Cloud Changes: `workbench/contrib/editSessions`.
- [x] Remote Tunnels: `platform/remoteTunnel`, `workbench/contrib/remoteTunnel`, `extensions/tunnel-forwarding`, and `/cli` (Microsoft's Rust tunnels CLI).
- [x] (src part done 1.4b; extensions part earlier) Accounts: `extensions/microsoft-authentication`, `extensions/github`, `extensions/github-authentication`,
      `platform/defaultAccount`, `workbench/services/accounts`. **Keep** the core
      `workbench/services/authentication` (the extension API needs it).
- [x] Telemetry and experiments: 1DS appenders (`platform/telemetry/common/1dsAppender.ts`,
      `platform/telemetry/node/1dsAppender.ts` and friends), `platform/assignment`, `workbench/services/assignment`
      (tas-client), `workbench/contrib/{surveys,tags,editTelemetry,telemetry}`,
      `@microsoft/1ds-*` and `tas-client` dependencies. **Keep** the `ITelemetryService`
      interface with only the null implementation. Thousands of call sites use it and it costs nothing.
- [x] `platform/dataChannel`, `workbench/services/dataChannel`, `workbench/contrib/{emergencyAlert,share,meteredConnection}`, `platform/meteredConnection`.
- [x] Issue reporter: `workbench/contrib/issue` (Help → Report Issue becomes a link to our repo).
- [x] Enterprise policy: `platform/policy` (native/file managed settings), `workbench/contrib/policyExport`,
      `@vscode/policy-watcher`.
- [x] (done: dev-tunnels, copilot-api, foundry-local-sdk, tas-client, 1ds, policy-watcher dropped; only `@microsoft/copilot-sdk` is still in `package.json`, check whether src still imports it) Dependencies tied to these: `@microsoft/dev-tunnels-*`, `@microsoft/copilot-sdk`, `@vscode/copilot-api`, `foundry-local-sdk`.
- [ ] **Keep:** `extensions/git`, `extensions/git-base`, `extensions/merge-conflict`, and the Extensions view + gallery (Open VSX).
- [x] Review `product.json#builtInExtensions` (`ms-vscode.js-debug`, `js-debug-companion`,
      `vscode-js-profile-table`). These are MIT-licensed JavaScript debugger extensions
      downloaded at build time, not cloud services. Proposed: keep `js-debug` (it's the JS/TS
      debugger) and drop the other two.

## 3. Other removals
- [x] Integrated browser: `platform/browserView`, `workbench/services/browserView`, `workbench/contrib/browserView`,
      `platform/webContentExtractor`, `extensions/simple-browser`.
- [x] Screenshot tool: `workbench/contrib/screenshotTool`.
- [x] Process explorer: `workbench/contrib/processExplorer`, `platform/process`, `workbench/services/process`.
- [x] (contrib/remote deleted) Remote development: `server/`, `/remote` (server package), `workbench/contrib/remote`,
      `extensions/vscode-test-resolver`, `/src/server-main.ts`, `/src/server-cli.ts`,
      `/src/bootstrap-server.ts`. **Keep** the local abstractions the core still calls
      (`IRemoteAgentService` returning "no remote", `platform/remote/common` types) until typecheck
      shows they can go too.
- [x] Extra themes: `extensions/theme-{abyss,kimbie-dark,monokai,monokai-dimmed,quietlight,red,solarized-dark,solarized-light,tomorrow-night-blue,modern-icons}`.
      **Keep** `extensions/theme-defaults` (Dark/Light Modern + High Contrast, needed for accessibility)
      and `extensions/theme-seti` (file icons). More themes install from Open VSX.
- [x] Profiles: `workbench/contrib/userDataProfile` (UI, profile switcher, import/export). **Keep**
      `platform/userDataProfile` / `workbench/services/userDataProfile` reduced to the single default
      profile. Nearly every service is wired through it.
- [x] Update: reduce `platform/update` + `workbench/contrib/update` to "Check for Updates…" and the
      restart notification, backed by the Rust updater (PLAN step 10). Delete the Electron/Squirrel
      implementations (`updateService.darwin.ts`, `updateService.win32.ts`, …).

## 4. Electron itself (as the Rust port replaces it)
- [x] `electron-main` folders, `/src/main.ts`, `/src/mainImpl.ts` (2026-12-26). `electron-utility` stays: it is the
      shared process, which runs under Node.
- [x] Electron packaging in `/build`, `/build/azure-pipelines`, the launch and Electron test scripts (2026-12-26).
- [x] Test suites that drive Electron or the removed server build: `test/{smoke,scenario,sanity,automation}`, `test/unit/electron` (2026-12-26).
- [x] Native addons no longer needed: `@vscode/sqlite3`, `native-keymap`, `native-is-elevated`, `@vscode/deviceid`,
      `@vscode/sudo-prompt`, `@vscode/windows-mutex`, `@vscode/os-proxy-resolver` (2026-12-26). Still used by the Node
      processes: `@vscode/spdlog`, `@parcel/watcher`, `kerberos`, `node-pty`, `@vscode/native-watchdog`. `@vscode/windows-registry` and
      `@vscode/windows-process-tree` are only imported in Windows branches.
- [x] No file imports `electron` except one test helper, `TestIPCFileSystemProvider` (2026-12-26): its tree-sitter
      tokenization test needs a DOM and file access in one process and can't run until it is ported to Node.

## Strip progress log

Group 1 landed in commit 35d3afc0. Helper approach: delete folders, drop import lines whose target file is gone,
then fix `pnpm run typecheck-client` errors by deleting the dependent code.

- 2026-12-01: Group 1 (AI) in `src/`: deleted all listed AI folders plus extra AI code: `platform/{artifactIntegrations,customizationMarketplace,sandbox,networkFilter}`,
  `workbench/services/{aiEmbeddingVector,aiRelatedInformation}`, all `mainThread*/extHost*` chat/lm/mcp/speech/ai/codeMapper/agent files,
  `workbench/browser/parts/{chat,sessions}`, `workbench/common/{agents*,chat*}`, `platform/environment/*copilotHome*`, terminal voice/agent-host/chat files,
  notebook chat, editor dictation, chat/agent component fixtures. `extHost.api.impl.ts` keeps `chat`/`lm`/`ai`/`speech`/`interactive` as inert no-ops.
  Also deleted (groups 2/3, per coordinator): `platform/browserView`, `workbench/{services,contrib}/browserView`, `platform/webContentExtractor`,
  `workbench/contrib/{editTelemetry,github,issue,screenshotTool,remoteTunnel,userDataProfile,policyExport}`, `platform/remoteTunnel`,
  `{platform,workbench/services}/assignment`, `src/vs/server` + `src/server-main.ts`, `src/server-cli.ts`, `src/bootstrap-server.ts`,
  release-notes editor (`contrib/update/browser/releaseNotes*`; Show Release Notes now opens `product.releaseNotesUrl`).
  typecheck-client: 3199 → ~215 errors. Next: remaining workbench call sites (gotoSymbolQuickAccess, tasks, notebook cell diagnostics, scm, terminal inline hint, configurationService).
- 2026-12-02: typecheck 59 → 0 by deleting the leftover callers (prompt-file API command, MCP/agent-host
  test stubs, M365 default account, experiment-driven configuration defaults, chat entitlement in the
  policy gate, MCP profile initializer, Quiet Light theme test). Kept from the experiment contribution:
  the reload of cached configuration defaults after extensions register (`ConfigurationDefaultsReloadContribution`).
  `test/unit/node/index.ts` reads the required Node version from `.nvmrc` (`/remote` is gone).
  Gates: typecheck 0, layers OK, compile OK, test-node 11282 passing, only the 14 known Extension Gallery failures.
- 2026-12-02: Settings Sync + Cloud Changes deleted together (editSessions imported userDataSync). Also deleted what only they used: profile import/export service and resources
  (`services/userDataProfile/browser/*Resource.ts`, `userDataProfileInit.ts`, `userDataProfileImportExportService.ts`), the `registerProfileContentHandler` proposed API with the
  configuration-editing gist handler, `workspaceIdentityService`, `remoteExtensionsInit`, web `SwitchProductQualityContribution`, sync UI in settings editor/extensions view.
  Kept `IEditSessionIdentityService` (git uses the identity-provider API). Gates: typecheck 0, layers OK, compile OK, test-node only the 14 Gallery failures.
- 2026-12-02: dataChannel, emergencyAlert, share, meteredConnection deleted with their ext-host glue (`mainThread/extHost` Share, DataChannels, MeteredConnection) and proposed APIs
  `dataChannels`, `shareProvider`, `envIsConnectionMetered` (git autofetch no longer checks metered). `window.*LinkPresentation*` (proposed, used by markdown-language-features) kept as an inert no-op.
  Inline-completion telemetry/structured-logger plumbing that only fed the data channel was deleted. Also deleted early (metered coupling): the Electron update implementations in
  `platform/update/electron-main` (abstract/darwin/win32/linux/snap services, scheduler, not-available dialog, win32UpdateType) and the Inno Setup mutex code in `code/electron-main`.
  Gates: typecheck 0, layers OK, compile OK, test-node 10798 passing, only the 14 Gallery failures.
- 2026-12-02: Process explorer deleted (`contrib/processExplorer`, `platform/process`, `services/process`) plus its main-process channel in `code/electron-main/app.ts`. Gates green as above.
- 2026-12-02: deleted Settings Sync + Cloud Changes (9411f9e6), dataChannel/share/meteredConnection/emergencyAlert and the
  Electron update services (6d30077b), process explorer (ba5a7edc); each commit passed all four gates. Telemetry/experiments
  is half done on branch `wip/telemetry-strip` (~10 typecheck errors).
- 2026-12-05: Level 1 finished on `claude/L1-strip-finish`, merged into `claude/great-johnson-yfcc6q`: telemetry/experiments/surveys/workspace tags
  (9b1cab4b), default account + managed-settings UI (0c55ab98), policy implementations + `@vscode/policy-watcher` (fce79080), 1DS deps
  (90254167, c8ee972c), remote UI (3e63c6aa), update UI reduced (0f69af51, e906c0f2). Groups 1-3 are done except the open boxes above
  (extension API inert namespaces, `chat.*` settings, `@microsoft/copilot-sdk`, which need a check); group 4 is per-channel work.
  Gates: typecheck 0, layers OK, compile OK, test-node only the 14 Gallery failures, cargo test 19 passed.
- 2026-12-05 (dead-code cleanup): Settings Sync leftovers `isMachineScoped`, `SETTINGS_SYNC`,
  `--do-not-sync`, `settingsSyncOptions` (23e98cd6); extensions grunt, gulp, jake, hlsl, shaderlab, razor, pug,
  groovy, julia, clojure, fsharp, vb, coffeescript (62d5b03a); Markdown rich-link cards + `linkPresentation` API
  (d7683bd1; commit-link opening kept, 11a317a2); `policiesData`, `FilePolicyService`, agents stubs,
  `getWorkbenchMissionControlOptions` (89e41670); `PolicyConfiguration` (77e71dbe); Copilot mission control,
  agents-window settings/profile, `policyFile` (511c62cb, 1b00cc5e; a kept GraphQL test restored in 4e6452b3);
  sessions-window mode (e8eea203) and its dead `when` clauses. Gates: typecheck 0, layers OK, compile OK,
  test-node 10,371 passing + 14 known failures, cargo test 26 passed.
- 2026-12-26, simplify round (`git log --grep=simplify`): files nothing loads (web workbench, browser-only extension
  services, part grid, component leftovers), telemetry-only contributions, chat, agent and voice leftovers in kept
  features, the private marketplace, the Electron archive (`node_modules.asar`) paths, and the web, server, Windows and
  Linux packaging.
- 2026-12-26, second simplify round (ROADMAP 10.2-10.7): usage reporting and the experiment client in the built-in
  extensions, git's AI co-author setting, the OAuth client, Monaco as a product, the `editorView` renderer with its three
  settings, and all of the diagnostics service but one method.
- 2026-12-27, third simplify round (ROADMAP 10.8): the Node command line program (`--install-extension` from a shell has no
  implementation now), the component explorer and its fixtures, `platform/github` with the private module
  `@vscode/internal-github` ("Performance Issue" opens a new report without searching for an existing one), and the
  `editor.experimentalGpuAcceleration` renderer.
