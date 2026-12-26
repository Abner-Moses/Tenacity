# Built-in extensions: git, TypeScript, Markdown and the rest

**What it is.** `extensions/` holds the extensions that ship with the app. Each is its own package, talks only to the
`vscode` API and is built by its own `esbuild.mts`. The largest inherited ones: terminal completion (70,900 lines, almost all
of it lists of commands), git (25,200), TypeScript (20,000), Markdown (16,300), PHP (7,300), HTML (4,300), Emmet (4,200).
Our own three are in [language-extensions.md](language-extensions.md).

**Is the shape right?** Yes. They are independent and upstream keeps them that way. The excess is the same in most of
them: a second build for browsers, and reporting to Microsoft that is switched off.

### EXT-1: Browser versions of 16 extensions that nothing builds or loads

66 files: `extensions/*/esbuild.browser.mts`, `extensions/*/tsconfig.browser.json`, the `browser/` folders of the CSS, HTML, JSON and Emmet
extensions, `extensions/typescript-language-features/web/`, for example `extensions/typescript-language-features/src/extension.browser.ts:1` · inherited · about -3,000 lines · risk: low

- **Now:** each has an entry point for VS Code in the browser. Only the `compile-web` tasks build them, and those go with
  [BUILD-2](build-and-tests.md). All 16 also have a normal entry point (`main`), which our extension host uses.
- **Simpler:** delete the files, the `browser` field and the `*-web` scripts (38 lines in the `package.json` files).
- **Callers and risk:** the server files with `startServer(connection, runtime)` were split so that both versions could share them.
  Leave that split; it costs nothing.
- **Check:** `pnpm run compile`; open a CSS, HTML, JSON, TypeScript and Markdown file.

### EXT-2: Usage reporting in six extensions, and an experiment client in one

`extensions/git/src/main.ts:14`, `extensions/typescript-language-features/src/extension.ts:47-54`,
`extensions/typescript-language-features/src/experimentationService.ts:15`, `extensions/typescript-language-features/src/ui/suggestNativePreview.ts:48`,
`extensions/markdown-language-features/src/telemetryReporter.ts:46`,
`extensions/merge-conflict/src/documentMergeConflict.ts:7`,
`extensions/html-language-features/client/src/node/htmlClientMain.ts:11`, `extensions/json-language-features/client/src/node/jsonClientMain.ts:14` · inherited · about -500 lines and two packages · risk: low

- **Now:** git, TypeScript, Markdown, HTML, JSON and merge conflict each bundle `@vscode/extension-telemetry` with Microsoft's
  key (`aiKey`). TypeScript also bundles `vscode-tas-client`, which asks a Microsoft server which experiment the user is in,
  to decide whether to advertise TypeScript 7. **Nothing is sent today:** the telemetry level is always "none", and both
  packages check it first (checked in the code of `vscode-tas-client`; for the other package, in our side of the API).
- **Why it matters more than its size:** that one check is all that stands between users and reports to Microsoft.
  Removing the code is safer than relying on it.
- **Simpler:** delete the calls, the reporters, `suggestNativePreview.ts`, `experimentationService.ts`, the `aiKey` fields
  and the two dependencies. Markdown and TypeScript route everything through one reporter object each, so start there.
- **Check:** `pnpm run compile`; the source control view, a merge conflict, a Markdown preview, TypeScript errors.

### EXT-3: Git calls chat commands that do not exist

`extensions/git/src/repository.ts:1230`, `:1293`, `:1377`, `:1443`, `:1446`, `:1449-1498`, `:1573`, `:2269`, `:2279`, `:2314`,
`extensions/git/package.json:3770`, `extensions/git/src/util.ts:894` · inherited · about -90 lines · risk: low

- **Now:** after staging, committing or discarding, git runs `_chat.editSessions.accept` and `_aiEdits.*`. No code
  registers these commands any more. Nobody waits for the answer, so each call ends as an unhandled "command not found" error.
  The setting `git.addAICoAuthor` promises a "Co-authored-by: Copilot" line that can never be added.
- **Simpler:** delete the calls, `appendAICoAuthorTrailer`, its call at `repository.ts:1419`, the setting and its texts, and
  `isCopilotWorktreeFolder`.
- **Unconfirmed:** whether the errors reach a log users see. Stage a file and look at the extension host log.
- **Check:** git extension tests; stage, commit, discard.

### EXT-4: Command lists for Microsoft tools

`extensions/terminal-suggest/src/completions/azd.ts:1`, `extensions/terminal-suggest/src/completions/copilot.ts:1`,
`extensions/terminal-suggest/src/completions/code-insiders.ts:1`, `extensions/terminal-suggest/src/completions/code-tunnel.ts:1`,
`extensions/terminal-suggest/src/completions/code-tunnel-insiders.ts:1` · inherited · about -7,300 lines · risk: low

- **Now:** the terminal completes subcommands from big hand-made lists. These five are for the Azure developer tool
  (7,083 lines), Copilot and VS Code's own tunnels. All lists load when the extension starts.
- **Simpler:** delete the five and their lines in `terminalSuggestMain.ts:10-16`, `:59-65`. Terminal users of those tools
  lose suggestions, nothing else. Keep `code.ts`: many people have VS Code next to this app.
- **Check:** the extension's own tests; `code-insiders.test.ts` goes too.

## Looks odd, leave alone

- `languageModelCache.ts` and `validation.ts` exist three times (CSS, HTML, JSON), nearly identical. Each server is a separate
  package upstream; sharing 200 small lines would make every merge harder.
- `startServer` in the HTML and JSON servers (490 to 520 lines) is a list of handlers.
- Generated completion lists under `terminal-suggest/src/completions/upstream/` are data, not code.

## Coverage

Read: activation, telemetry and experiment code, the git parts named here, `getStatus` in git, `dispatchEvent` in the TypeScript client. Measured
only: Markdown, Emmet, PHP, npm, the language servers. Grammar, theme and snippet extensions were not read; they are data.
