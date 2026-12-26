# Build, scripts, dependencies and test harness

**What it is.** Four layers:

- Our own scripts in `scripts/*.mjs` fetch Node and the Python tools, collect everything the app needs into
  `.build/stage`, and build the `.app` and `.dmg` (280 lines).
- The inherited build in `build/` (about 33,000 lines without the lock file). `pnpm run compile` uses a small part of it.
- `package.json`: 47 dependencies, 69 development dependencies and 60 commands.
- Test runners in `test/`, `extensions/vscode-*-tests` and `build/**/test`.

**Is the shape right?** Our own scripts, the CI file (`.github/workflows/macos.yml`) and the four gates are fine: small
and direct. The inherited part still serves products we don't build: VS Code for the web, the remote server, the
separately published Monaco editor, Microsoft's release pipeline and its team tools. All of that can go without touching
what ships. Because upstream merges into `build/` are rare here (the strip already deleted 74,000 lines of it), the cost
of diverging is small.

Two steps in `scripts/stage-resources.mjs` look odd and are right, leave alone: the shared `node_modules/.pnpm` for all
extensions (`:58-103`) saves over 100 MB, and the `sourceURL` stripping (`:32-41`) keeps build-machine paths out of the app.

### BUILD-1: Six unused packages ship inside the app, and three more only matter at build time

`package.json:82`, `:83`, `:92`, `:114`, `:117`, `:118`, `:119` (unused); `:85`, `:120`, `:128` (build or test only);
`:148`, `:144`, `:131`, `:177`, `:196` (unused development packages) · inherited · about 40 MB of the 116 MB staged root
`node_modules` · risk: low

- **Now:** everything under `dependencies` is copied into the app by `stage-resources.mjs:86-103`.
  | Package | Used by | Size |
  |---|---|---|
  | `playwright-core` | nothing | 12.7 MB |
  | `@devcontainers/cli` | nothing | 1.9 MB |
  | `@hpke/core` (and `@hpke/common`) | nothing | 1.8 MB |
  | `libsodium-wrappers` (and `libsodium`) | nothing | 1.8 MB |
  | `@vscode/sandbox-runtime` | nothing | 1.4 MB |
  | `ssh2` (and `cpu-features`) | nothing | 2.4 MB |
  | `open` | `scripts/code-server.js`, `scripts/code-web.js` only (see BUILD-2) | 0.1 MB |
  | `zod` | test fixtures only; the Markdown extension has its own | 8.3 MB |
  | `@vscode/codicons` | copied into `src/` by the build | 5.7 MB |
  | `tar` | `build/lib/util.ts:18` only | 4.2 MB |
- **Simpler:** delete the first seven. Move the last three to `devDependencies`. Delete `@playwright/cli`, `@types/ssh2`,
  `json-schema-to-typescript` and `typanion` from `devDependencies` (no import, no command uses them).
- **Callers and risk:** checked by searching every tracked source, script and config file for each name. `ws` also has no
  import of its own, but `chrome-remote-interface` needs it; drop our entry, keep that one's. The Windows packages
  (`@vscode/windows-*`, `windows-foreground-love`) are left out here because Windows comes later.
- **Check:** `pnpm install`, the four gates, stage the app, open a terminal and a Markdown preview.

### BUILD-2: Scripts for the web version and the remote server, which are gone

`scripts/code-web.js:1`, `scripts/code-server.js:1` and 9 more files · inherited · about -640 lines, -26 files ·
risk: none

- **Now:** `scripts/code-web.*`, `scripts/code-server.*`, `scripts/test-web-integration.*`, `scripts/xterm-*.ps1`,
  `scripts/generate-definitelytyped.sh`, `test/integration/browser/`, and the whole folder `resources/server/` start or
  package a server whose code (`out/server-main.js`) no longer exists.
- **Simpler:** delete them, plus `scripts/package.json` (only these scripts use it), the `web`, `compile-web`,
  `watch-web` and `*-webd` commands (`package.json:39`, `:41`, `:43`, `:66`, `:67`, `:69`) and the tasks that call them
  (`.vscode/tasks.json:278`, `:305`, `:331`, `:359`, `:388`). Keep `scripts/xterm-update.js`: it updates xterm versions.
- **Check:** `git grep -n "code-server\|code-web\|resources/server"` finds nothing outside docs and test data.

### BUILD-3: Installer files for Windows and Linux, and icons nothing uses

`resources/win32/` (52 files), `resources/linux/` (16 files), `resources/completions/`, `resources/darwin/*.icns` (29
files), `resources/darwin/bin/code.sh` · inherited · about -100 files, 9 MB together with `resources/server/` · risk: none

- **Now:** nothing in the repository reads them. The app's icon is in `src-tauri/icons`, and the only file used from
  `resources/darwin` is `bin/tenacity`. They carry VS Code and Copilot names.
- **Simpler:** delete. When Windows starts, Tauri's own installer is the starting point, not these Inno Setup and Snap files.
- **Check:** `git grep -n "resources/win32\|resources/linux\|\.icns"`; one hit remains in `build/filters.ts:96`, `:193`
  (delete those lines too).

### BUILD-4: Build files that no command reaches

`build/lib/dependencyReleaseAge.ts:1` and 18 others · inherited · about -4,500 lines · risk: low

- **Now:** starting from every command in `package.json` and every gulp file, 19 files (3,179 lines) are never loaded:
  `build/lib/{dependencyReleaseAge,screenshotDiffReport,screenshotBlocksCi,screenshotComment,builtInExtensionsCG,preLaunch,download}.ts`,
  `build/setup-npm-registry.ts`, `build/npm/{update-localization-extension,installWithoutSaving}.ts`, and all of
  `build/vite/` and `build/rspack/`. Of these, `package.json:58`, `:60`, `:68` and `:77-79` name a few in commands that
  only make sense in Microsoft's setup (`../vscode-packages/...`).
- **Tests of deleted files:** `build/lib/test/issueTriage.test.ts:12` (560 lines) and
  `build/lib/test/rulesets.test.ts:8` import files under `.github/` that the strip removed. They fail on every run of
  `pnpm run test-build-scripts`; `docs/HANDOFF.md` lists them as known failures.
- **Broken:** `build/vite/mobile-multi-diff.ts:9-15` imports `src/vs/sessions`, which is gone.
- **Simpler:** delete the files, their tests and those commands. `.vscode/tasks.json:423` ("Ensure Prelaunch
  Dependencies") uses `preLaunch.ts` for the Electron dev start; delete it too.
- **Check:** the four gates and `pnpm run test-build-scripts`: two of its three failures disappear.

### BUILD-5: The bundler has four targets, and we use none of them

`build/next/index.ts:58`, `:121-190`, `:353-385`, `build/lib/esbuild.ts:11-25`, `:51` · inherited · -120 lines now, up to
-1,900 · risk: low

- **Now:** `build/next/index.ts` can bundle for `desktop`, `server`, `server-web` and `web`. Its caller
  `runEsbuildBundle` has no caller. The app ships unbundled files (`docs/WORKAROUNDS.md` W71: "until a gulp bundle step
  exists").
- **Simpler:** delete the three server and web targets in any case. For `desktop` there are two honest choices: use it
  (it looks like the missing bundle step; unconfirmed until someone runs the app on its output), or delete `bundle()` with
  `nls-plugin.ts`, `private-to-property.ts` and their tests. Recommended: try it first, as its own task; W71 already
  asks for it.
- **Callers and risk:** `transpile` and `build-fast` in the same file are used every day; keep them.
- **Check:** `pnpm run compile`; for the bundle, `node build/next/index.ts bundle --out out-vscode` and start the app on it.

### BUILD-6: Release pipeline tasks for extensions

`build/gulpfile.extensions.ts:241-292`, `build/lib/extensions.ts:70-600` · inherited · about -500 lines · risk: medium

- **Now:** `compile-extensions-build`, `compile-native-extensions-build`, `compile-non-native-extensions-build` and
  `bundle-marketplace-extensions-build` package the built-in extensions into `.build/extensions` for Microsoft's
  pipeline. `scripts/stage-resources.mjs:44-56` does that job for us by copying.
- **Simpler:** delete the tasks and the functions only they use. Keep `compile-extensions`, `compile-extension-media`
  and `scanBuiltinExtensions`.
- **Callers and risk:** `build/lib/extensions.ts` mixes both uses; go function by function with the type checker.
  Unconfirmed: the exact split. `pnpm -C build run typecheck` after each deletion confirms it.
- **Check:** `pnpm run compile`, `pnpm run gulp watch-extensions`.

### BUILD-7: Building Monaco as a separate npm package

`build/gulpfile.editor.ts:44-230`, `build/lib/standalone.ts:1`, `build/lib/treeshaking.ts:1`, `build/monaco/`,
`test/monaco/` · inherited · about -1,900 lines · risk: medium

- **Now:** `editor-distro` cuts the editor out of the source tree and publishes it as `monaco-editor-core`. We don't
  publish it.
- **Simpler:** delete `editor-distro`, `extract-editor-src`, `compile-editor-esm`, `standalone.ts`, `treeshaking.ts` and
  `test/monaco/`. Whether the source half (`src/vs/editor/standalone`, `src/vs/monaco.d.ts`, `build/lib/monaco-api.ts`,
  the `monaco-typecheck` step inside every `compile`) goes too is decided in [EDIT-2](base-and-editor.md): yes.
- **Check:** `pnpm run compile`.

### BUILD-8: The screenshot fixture system (deleted 2026-12-27)

`src/vs/workbench/test/browser/componentFixtures/` (43 files with its desktop twin, 11,300 lines), `test/componentFixtures/`,
`.vscode/tasks.json:527` · inherited · about -14,000 lines · risk: low

- **Now:** "component fixtures" draw single widgets so Microsoft's pipeline can take screenshots and compare them. The
  pipeline and the callers of the comparison script are gone. Three of its browser tests are about chat (`test/componentFixtures/playwright/tests/chat*.spec.ts`).
- **Simpler:** delete both folders, the `*.fixture.ts` files elsewhere in `src`, and the packages
  `@vscode/component-explorer` and `@vscode/component-explorer-cli`.
- **Callers and risk:** no product code imports them. We lose a way to look at widgets in isolation that no document
  mentions and nobody here has used. The two `*.test.ts` files inside only test the fixtures.
- **Check:** `pnpm run typecheck-client`, `pnpm run test-node`.

### BUILD-9: Extension tests that cannot run

`.vscode-test.js:126`, `extensions/vscode-api-tests/`, `extensions/vscode-colorize-tests/`,
`extensions/vscode-colorize-perf-tests/` · inherited · up to -480,000 lines, almost all sample files and recorded results · risk: low

- **Now:** `pnpm run test-extension` starts `scripts/code.sh`, the Electron dev launcher. That file is gone, so none of
  these suites can start. `pnpm run compile` still builds all three on every run (`build/gulpfile.extensions.ts:75-77`).
- **Simpler:** delete `vscode-colorize-perf-tests` now: it only measures speed. For the other two choose one: point
  `fromPath` at `target/debug/tenacity` and see whether the test tool can drive it, or delete them. The API tests are the
  only end-to-end check of the extension API, so trying first is worth an hour. Inside them, `chat*.test.ts`,
  `lm.test.ts` and `browser*.test.ts` test removed features and can go either way.
- **Check:** `pnpm run compile` gets faster and still passes.

### BUILD-10: Two scripts that download, check a hash and unpack

`scripts/fetch-node.mjs:1-59`, `scripts/fetch-python-tools.mjs:1-55` · ours · about -45 lines · risk: low

- **Now:** both read a pinned version and hash, skip if up to date, download, compare SHA-256, unpack with `tar` into a
  temporary folder and move the result. `fetch-node.mjs:39-43` also downloads the release's own hash list, although the
  hash it must match is already pinned at `:12-17`. `fetch-python-tools.mjs:15-17` keeps a second name for one value and
  wraps the whole body in a bare block, both left from an earlier loop.
- **Simpler:** put Node into `scripts/python-tools.json` (rename it `tools.json`) as a third entry and let one script do
  all three. The pinned hash check stays exactly as strict.
- **Callers and risk:** CI runs both (`.github/workflows/macos.yml:55-56`), `stage-resources.mjs:19` names them, docs
  name them. Node must stay equal to `.nvmrc`: keep that comparison.
- **Check:** delete `.build/node` and `.build/tools`, run it twice: first downloads, second says "up to date".

### BUILD-11: Editor and lint settings that point at files that are gone

`eslint.config.js:107`, `:124-127`, `:368-400`, `:1078`, `:1609-1646`, `.eslint-allowed-bracket-notation-files:12`,
`.vscode/` · inherited · about -7,000 lines · risk: low

- **Now:** 80 of 566 exact paths in `eslint.config.js` don't exist, nor do 172 of 302 in
  `.eslint-allowed-bracket-notation-files`. Two of the custom rules only guard the removed agent host
  (`code-no-private-agent-host-meta-import`, `code-agent-host-uri-mapping`). `.vscode/notebooks/`, `.vscode/searches/`
  and `.vscode/extensions/` (6,400 lines) are Microsoft's issue triage, their release checklist and team tools.
  `.vscode/launch.json:251` starts `scripts/code-agent-host.js`, which is gone.
- **Simpler:** delete the dead paths, the two rules with their tests, and those three `.vscode` folders. Keep in
  `launch.json` and `tasks.json` only entries that work with the Tauri app.
- **Check:** `pnpm run oxlint` gives the same result before and after.

### BUILD-12: Small things in our staging script

`scripts/stage-resources.mjs:106`, `:109-111` · ours · -4 lines · risk: none

- `out/main.js` and `out/mainImpl.js` in the prune list: `compile` empties `out/` first (`build/gulpfile.ts:38`), and
  nothing produces them any more.
- `for (const base of [ ...one path... ])`: a loop over one element. Use a constant.

### Bugs seen on the way (not fixed)

- `scripts/fetch-python-tools.mjs:42`: the semicolon ended up inside the comment. It works because JavaScript inserts one.
- `package.json:2`, `:203`, `:206`: the name is still `code-oss-dev` and the repository and bug links point to
  Microsoft's project. The file ships inside the app and the repository will be published.
