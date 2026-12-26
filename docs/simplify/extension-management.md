# Extension management: finding, installing and updating extensions

**What it is.** Four layers. The shared process installs and removes files (`src/vs/platform/extensionManagement`, 10,600
lines without tests). The window decides what is enabled (`src/vs/workbench/services/extensionManagement`, 6,400). A third
folder starts extension hosts (`services/extensions`, 10,800). The Extensions view is on top
(`src/vs/workbench/contrib/extensions`, 20,800). All inherited; the gallery is Open VSX.

**Is the shape right?** The layers are. But every layer is written for three places an extension can live: this Mac, a
remote server, a browser. Here only the first exists. Unloaded files, among them the browser one, are in
[unreachable-files.md](unreachable-files.md).

### EXTM-1: Two of the three "extension servers" can never exist

`src/vs/workbench/services/extensionManagement/electron-browser/extensionManagementServerService.ts:25-26`, `:36-45`,
`src/vs/workbench/services/extensionManagement/common/extensionManagementService.ts:122-127`, `:325-423`, `:698-742`,
`src/vs/workbench/contrib/extensions/browser/extensionsActions.ts:879-929`, `:2828-2849`, `:2873-2905`, `:2932-2937`, `:3073-3290`,
`src/vs/workbench/contrib/extensions/browser/extensionsViewlet.ts:220-257`,
`src/vs/workbench/services/extensionManagement/electron-browser/remoteExtensionManagementService.ts:29` · inherited · about -800 lines · risk: medium

- **Now:** `webExtensionManagementServer` is the constant `null`. `remoteExtensionManagementServer` is set only when the
  window has a remote connection, which needs `remoteAuthority`; our window configuration never sets it. Still, 144
  lines in 28 files ask for one of the two and then choose between servers: install here or there, install on both,
  copy local extensions to remote, enabled there but not here.
- **Simpler:** remove both fields and let the type checker show each branch. `getServersToInstall`, for example, becomes
  the local server. The actions "Install in Remote", "Install in Browser" and the two "Install Local/Remote Extensions"
  go. `computeAndUpdateStatus` (`extensionsActions.ts:2662`, 292 lines, 74 branches) loses about 60 lines.
- **Callers and risk:** this follows the project's own rule (a removed feature takes its branches along). It does not
  touch `IRemoteAgentService`, which stays as decided. The enablement rules are easy to get wrong, so go file by file.
- **Check:** `extensionEnablementService.test.ts`, `extensionsActions.test.ts`; install, disable, update, uninstall,
  install from a `.vsix`, install an extension pack.

### EXTM-2: The version choice written twice in the gallery query

`src/vs/platform/extensionManagement/common/extensionGalleryService.ts:1310-1325`, `:1337-1362` · inherited · about -20 lines · risk: low

- **Now:** `queryGalleryExtensions` builds the identifier, looks up the pre-release wish and asks for the matching version
  in two identical blocks, one for "all versions" and one for "latest version".
- **Simpler:** one local function that takes the raw extension and returns the match; both loops call it.
- **Looks odd, is fine:** the function calls itself once for the extensions that need all versions. It goes one level
  deep, because the second call takes the other branch.
- **Check:** `extensionGalleryService.test.ts`; search, and update an extension that has a pre-release.

### EXTM-3: Recursion with a list passed along, to undo a failed install

`src/vs/platform/extensionManagement/common/abstractExtensionManagementService.ts:494-514`, `:537` · inherited · about -12 lines · risk: low

- **Now:** `getAllDepsAndPacks` collects the dependencies of an extension by calling itself. It passes the result list in,
  changes it, returns it and assigns it again. The caller then cuts off the first entry.
- **Simpler:** a `for…of` over a list also visits entries added during the loop:
  ```ts
  const ids = [result.local.identifier.id.toLowerCase()];
  for (const id of ids) {
    const manifest = installExtensionResultsMap.get(`${id}-${profile}`)?.local?.manifest;
    for (const dep of [...manifest?.extensionDependencies ?? [], ...manifest?.extensionPack ?? []]) {
      if (!ids.includes(dep.toLowerCase())) { ids.push(dep.toLowerCase()); }
    }
  }
  ```
- **Callers and risk:** one caller, the rollback. The rollback itself protects users from half-installed packs: keep it.
- **Leave alone:** `getAllDepsAndPackExtensions` (`:654`) also calls itself, but asks the gallery at each step and handles
  errors differently per kind. A loop would not be simpler.
- **Check:** install an extension pack with one member that cannot be installed; nothing of the pack may stay.

### EXTM-4: The same "already being uninstalled?" block twice

`src/vs/platform/extensionManagement/common/abstractExtensionManagementService.ts:838-845`, `:858-865` · inherited · about -8 lines · risk: low

- **Now:** `uninstallExtensions` checks for a running task, waits for it or creates one, first for the extension and again for the
  same extension in each other profile.
- **Simpler:** put the check into `createUninstallExtensionTask` (`:795`), which both already call.
- **Check:** remove an extension installed in two profiles.

## Possible bug

`src/vs/workbench/contrib/extensions/browser/extensionsActions.ts:2697`: the link in "This extension is deprecated …
Configure these settings" ends in `}})` instead of `})`. The stray `}` becomes part of the link's arguments, which then
cannot be read, so Settings opens without the filter. Upstream has the same line.

## Coverage

Read: the server service, `installExtensions`, `uninstallExtensions`, the dependency search, the gallery query, the status
function. Measured only: `extensionsWorkbenchService.ts`, the extension editor and views, the extension host
managers in `services/extensions`. Signature checks were not judged: they are security.
