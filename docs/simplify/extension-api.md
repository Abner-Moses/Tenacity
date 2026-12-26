# Extension API: the `vscode` module extensions call

**What it is.** `src/vs/workbench/api` (71,500 lines without tests). Extensions run in their own process. Each API area
therefore has two halves that send messages to each other: `api/common/extHost*.ts` in the extension host and
`api/browser/mainThread*.ts` in the window. `extHost.protocol.ts` lists the 802 messages between them. All inherited.

**Is the shape right?** Yes. Two halves per area is what a process boundary costs, and the type checker verifies both
sides. `createApiFactoryAndRegisterActors` (`src/vs/workbench/api/common/extHost.api.impl.ts:125`, 2,173 lines) is long
because it is the API written out as one object per namespace. Splitting it would hide that.
Unloaded files: [unreachable-files.md](unreachable-files.md).

### API-1: A complete OAuth client whose only callers were MCP and the agents

`src/vs/workbench/api/common/extHostAuthentication.ts:274-368`, `:410-1050`, `src/vs/workbench/api/node/extHostAuthentication.ts:26-322`,
`src/vs/workbench/api/node/loopbackServer.ts:45`, `src/vs/workbench/api/browser/mainThreadAuthentication.ts:168-203`, `:332`,
`src/vs/workbench/services/authentication/browser/authenticationService.ts:367-390`,
`src/vs/workbench/services/authentication/browser/dynamicAuthenticationProviderStorageService.ts:16`,
`src/vs/workbench/contrib/authentication/browser/actions/manageDynamicAuthenticationProvidersAction.ts:33` · inherited · about -1,900 lines · risk: low

- **Now:** "dynamic authentication" registers this app with an unknown sign-in server, opens a browser, runs a local web
  server to catch the answer, and stores and renews tokens. It starts in `createDynamicAuthenticationProvider`. Upstream
  had two callers, `mainThreadMcp.ts` and `agentHostAuth.ts`. Both are deleted; only a test calls it now.
- **Simpler:** delete that method, the provider classes, the local web server, the token storage service, the "manage"
  command and the messages between the halves. In `src/vs/base/common/oauth.ts` (1,423 lines) keep only what other code
  imports: `scopesMatch`, `getClaimsFromJWT`, `fetchResourceMetadata`, `parseWWWAuthenticateHeader` and their types. That
  is several hundred lines more, not counted above.
- **Callers and risk:** the public `vscode.authentication` API uses the other half of these files and stays: extensions
  that bring their own sign-in keep working. Less security-sensitive code is a gain in itself.
- **Check:** `pnpm run typecheck-client`, `pnpm run test-node`; sign in with one marketplace extension that has its own
  account provider.

### API-2: Seven messages nobody sends

`src/vs/workbench/api/common/extHost.protocol.ts:1515`, `:1527`, `:2081-2083`, `:2534`, `:2536`, `:2540`, `:2595`, `:2793` · inherited · about -70 lines · risk: low

- **Now:** `$handleTelemetry`, `$customExecutionComplete`, `$acceptProcessAckDataEvent`, `$acceptProcessResize`,
  `$acceptProcessRequestLatency`, `$jsonTasksSupported` and `$isPowerSaveBlockerStarted` are declared and implemented, but
  no code calls them. `ExtHostHeapServiceShape` has neither an implementation nor a user.
- **Simpler:** delete declaration and implementation. A script found a sender for
  every other message, by name.
- **Check:** `pnpm run typecheck-client`; run a custom task and an extension terminal.

### API-3: Four passes over all problems to sort them by severity

`src/vs/workbench/api/common/extHostDiagnostics.ts:135-149` · inherited · -9 lines · risk: low

- **Now:** when a file has more problems than the limit, a labelled double loop walks the whole list once per severity and
  breaks out of both loops when full.
- **Simpler:** the severities are the numbers 0 to 3 and the built-in sort keeps equal items in order:
  ```ts
  marker = diagnostics.toSorted((a, b) => a.severity - b.severity).slice(0, this._maxDiagnosticsPerFile)
    .map(d => ({ ...converter.Diagnostic.from(d), modelVersionId: this._modelVersionIdProvider(uri) }));
  ```
- **Callers and risk:** one difference: a problem with an invalid severity is dropped today and kept by this version, as
  it already is below the limit.
- **Check:** `extHostDiagnostics.test.ts` covers the limit; add one line there for the order.

### API-4: Small leftovers in two busy files

`src/vs/workbench/api/common/extHostConfiguration.ts:340-342`, `src/vs/workbench/api/common/extHostFileSystemEventService.ts:165`, `:188` · inherited · -4 lines · risk: none

- `_toMap` builds a map with `reduce`; `new Map(scopes)` is the same.
- `excludes.length === 0` is always true there (the list was created empty 29 lines above), so the later
  `else if (!recursive)` is a plain `else`.
- **Check:** the two test files next to them.

## Possible bug

`src/vs/workbench/api/common/jsonValidationExtensionPoint.ts:84`: when one extension declares `jsonValidation` wrongly, `return` ends the check for all extensions
after it. The sister function for registries uses `continue` (`:122`). Only warnings are lost, so the effect is small.

## Looks odd, leave alone

- `getConfiguration` (`extHostConfiguration.ts:167`) wraps values in layers of proxies. Extensions may change the object they
  get without changing the setting; the proxy copies only when they do.
- `createExtHostComments` and `createExtHostQuickOpen` are 700 to 840-line functions because the classes inside share
  private variables. Unwrapping them is a large diff for no gain.

## Decision to revisit, with its cost: inert chat types

The rule is that `vscode.chat` and `vscode.lm` keep their shape. The cost: about 1,200 lines of classes in
`extHostTypes.ts` (region at `:3074`) and 35 type files in `src/vscode-dts` with 6,200 lines. Most are *proposed* API, which only
extensions on an allow list may use. The stable part is small. Keeping only the stable part would remove about 5,000
lines; an extension that needs the proposed part cannot work here anyway.

## Coverage

All message declarations were checked for senders by script. Read: authentication, configuration, diagnostics, file
events, JSON validation. Only measured: the language features, notebooks, debugging, testing and tree views.
