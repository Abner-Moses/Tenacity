# Files the app never loads

These 256 files in `src/` (44,155 lines) are not reachable from any program the app starts. Checked against commit `834a0730`.
Numbers in brackets are lines. This list is the evidence for findings in the other files here; delete it when they are done.

## How it was made

1. Start from every entry point: `vs/code/electron-browser/workbench/workbench.ts`, `bootstrap-fork.ts`,
   `sharedProcessMain.ts`, `ptyHostMain.ts`, `extensionHostProcess.ts`, `extensionHostWorkerMain.ts`, and the web workers:
   editor, notebook, language detection, local file search, output links, image encoder, TextMate, profile analysis.
2. Follow every import, dynamic import and path-like string (`vs/...` or `./...`) to other files. Tests don't count as
   entry points.
3. For each file left over, search the whole repository (Rust, preload, build, extensions, JSON, HTML) for its path. This
   found the files in "Keep" below.

Limits: this works per file. A reachable file can still hold unused exports. Type checking was not run after a trial
deletion, so delete in small groups and run `pnpm run typecheck-client`.

## Keep: loaded another way, or used by tests of live code

- `src/vs/editor/common/core/edits/`: arrayEdit.ts (91)
- `src/vs/editor/common/services/`: inMemoryTextModelService.ts (126)
- `src/vs/platform/files/common/`: inMemoryFilesystemProvider.ts (359)
- `src/vs/platform/instantiation/common/`: strictServiceCollection.ts (35)
- `src/vs/platform/remote/browser/`: remoteAuthorityResolverService.ts (139)
- `src/vs/platform/sign/browser/`: signService.ts (98)
- `src/vs/platform/workspaces/common/`: workspaceIdentifier.ts (35)
- `src/vs/workbench/contrib/terminal/browser/`: terminalTestHelpers.ts (19)
- `src/vs/workbench/contrib/webview/browser/pre/`: service-worker.js (825)
- `src/vs/workbench/services/files/browser/`: elevatedFileService.ts (29)
- `src/vs/workbench/services/remote/browser/`: remoteAgentService.ts (71)
- `src/vs/workbench/services/textfile/browser/`: browserTextFileService.ts (70)
- `src/vs/workbench/services/workingCopy/browser/`: workingCopyBackupService.ts (34), workingCopyBackupTracker.ts (59)
- `src/vs/workbench/services/workspaces/browser/`: workspaceEditingService.ts (70)

`service-worker.js` is served by `src-tauri/src/webview_server.rs:93`. The others are test helpers: they could move into
`test/` folders, which is not worth a merge conflict each.

## 1. Free to delete, together with their own tests (143 files, 24,211 lines)

Many of these are the browser version of a service whose desktop version is used. Their only importer is the web version,
so delete them in the same step as group 2.

These tests import a file from this group but also test live code. Edit them, don't delete them:
`platform/files/test/node/{nodejsWatcher,parcelWatcher,diskFileSystemProvider}.test.ts`,
`platform/request/test/common/requestService.test.ts`, `workbench/services/editor/test/browser/contentPart.test.ts`,
`workbench/services/extensions/test/browser/extensionService.test.ts`,
`workbench/contrib/tasks/test/browser/taskSystemReadiness.test.ts`,
`workbench/services/textfile/test/node/encoding/encoding.integrationTest.ts` (this one uses group 4).

- `src/vs/base/browser/`: htmlToMarkdown.ts (198)
- `src/vs/base/browser/ui/button/`: copyButton.ts (50), copyFeedback.ts (49)
- `src/vs/base/browser/ui/segmentedIconToggle/`: segmentedIconToggle.css (115)
- `src/vs/base/browser/ui/tree/`: indexTree.ts (60)
- `src/vs/base/browser/ui/tree/media/`: paneviewlet.css (13)
- `src/vs/base/common/`: editArcTracker.ts (366), envfile.ts (101), image.ts (175), jsonRpcProtocol.ts (304), managedSettings.ts (83), markdownLinks.ts (201), media.ts (23), sseParser.ts (247), uriTemplate.ts (292), zip.ts (92)
- `src/vs/base/node/`: crypto.ts (40), nodeStreams.ts (63), unc.ts (129)
- `src/vs/base/parts/ipc/browser/`: ipc.mp.ts (23)
- `src/vs/editor/browser/controller/editContext/native/`: debugEditContext.ts (246)
- `src/vs/platform/actionWidget/browser/`: multiSelectDropdown.ts (155), tabbedActionListWidget.css (192), tabbedActionListWidget.ts (1219)
- `src/vs/platform/actions/browser/`: actionWidgetDropdownActionViewItem.ts (110), actionbar.ts (40), buttonbar.css (30), buttonbar.ts (333)
- `src/vs/platform/clipboard/browser/`: clipboardService.ts (330)
- `src/vs/platform/domWidget/browser/`: domWidget.ts (167)
- `src/vs/platform/download/common/`: downloadIpc.ts (43)
- `src/vs/platform/editor/browser/`: editor.ts (75)
- `src/vs/platform/endpoint/common/`: licenseAgreement.ts (13)
- `src/vs/platform/extensionManagement/common/`: configRemotes.ts (115)
- `src/vs/platform/extensionResourceLoader/browser/`: extensionResourceLoaderService.ts (58)
- `src/vs/platform/files/browser/`: indexedDBFileSystemProvider.ts (436)
- `src/vs/platform/files/node/`: diskFileSystemProviderServer.ts (357)
- `src/vs/platform/github/common/`: githubUrls.ts (129), pullRequestFeedback.ts (20)
- `src/vs/platform/languagePacks/browser/`: languagePacks.ts (78)
- `src/vs/platform/log/common/`: bufferLog.ts (55), fileLog.ts (121)
- `src/vs/platform/observable/common/`: observableMemento.ts (89)
- `src/vs/platform/remote/common/`: remote.ts (7)
- `src/vs/platform/request/common/`: requestIpc.ts (75)
- `src/vs/platform/request/node/`: certificates.ts (85)
- `src/vs/platform/telemetry/node/`: telemetry.ts (56)
- `src/vs/platform/terminal/common/autoApprove/`: autoApproveEntryToRegex.ts (55), autoApproveParseSafety.ts (14), autoApproveRuleKeyForm.ts (27), cmdDelayedExpansion.ts (16), defaultAutoApproveRules.ts (253), gitAutoApproveRules.ts (35), powershellAutoApproveRules.ts (35), sedFileWriteParser.ts (211), sortAutoApproveRules.ts (25), suggestAutoApproveRules.ts (94)
- `src/vs/platform/terminal/node/`: nodePtyHostStarter.ts (57), ptyHost.ts (25)
- `src/vs/platform/tunnel/common/`: tunnelProxy.ts (22)
- `src/vs/platform/tunnel/node/`: selfSignedCert.ts (252), tunnelProxy.ts (530), tunnelStream.ts (176)
- `src/vs/platform/url/common/`: urlApprovalPatterns.ts (176)
- `src/vs/platform/userDataProfile/browser/`: userDataProfile.ts (108)
- `src/vs/platform/userDataProfile/node/`: userDataProfile.ts (94)
- `src/vs/workbench/browser/`: animatedCounterWidget.ts (151), changesStatsWidget.ts (61), feedbackInputWidget.ts (303)
- `src/vs/workbench/browser/media/`: animatedCounterWidget.css (22), changesStatsWidget.css (13), chatImagePreview.css (55), chatPills.css (456), feedbackInputWidget.css (117)
- `src/vs/workbench/browser/parts/activitybar/media/`: menuActivityBar.css (205)
- `src/vs/workbench/browser/parts/activitybar/`: menuActivityBar.ts (281)
- `src/vs/workbench/browser/parts/editor/`: dockedEditorInput.ts (59)
- `src/vs/workbench/browser/parts/partGrid/media/`: partGrid.css (328)
- `src/vs/workbench/browser/parts/partGrid/`: partGrid.ts (2369), partGridCardDrag.ts (612), partGridDnd.ts (554), partGridGap.ts (120), partGridMotion.ts (236), partGridReflow.ts (482)
- `src/vs/workbench/common/`: canvasReference.ts (45), sessionArtifactOpenTelemetry.ts (61), sessionComparisonConstants.ts (7), windowCommandContext.ts (18)
- `src/vs/workbench/contrib/codeEditor/browser/`: markdownEditorNudgeContext.ts (67)
- `src/vs/workbench/contrib/debug/browser/`: extensionHostDebugService.ts (176)
- `src/vs/workbench/contrib/debug/common/`: nullDebugService.ts (155)
- `src/vs/workbench/contrib/extensions/browser/`: browserRuntimeExtensionsEditor.ts (25)
- `src/vs/workbench/contrib/git/common/`: utils.ts (149)
- `src/vs/workbench/contrib/localization/browser/`: localization.contribution.ts (15)
- `src/vs/workbench/contrib/logs/browser/`: logs.contribution.ts (47)
- `src/vs/workbench/contrib/logs/common/`: logsDataCleaner.ts (44)
- `src/vs/workbench/contrib/markdown/browser/`: markdownSettingRenderer.ts (315), markedKatexSupport.ts (243)
- `src/vs/workbench/contrib/markdown/common/`: markedKatexExtension.ts (118)
- `src/vs/workbench/contrib/notebook/browser/diff/inlineDiff/`: notebookModifiedCellDecorator.ts (57)
- `src/vs/workbench/contrib/notebook/browser/viewModel/`: cellEdit.ts (78)
- `src/vs/workbench/contrib/preferences/browser/`: keyboardLayoutPicker.ts (192)
- `src/vs/workbench/contrib/splash/browser/`: splash.contribution.ts (28)
- `src/vs/workbench/contrib/tasks/browser/`: taskService.ts (45)
- `src/vs/workbench/contrib/testing/common/`: nullTestingService.ts (99)
- `src/vs/workbench/contrib/update/common/`: updateInfoParser.ts (206)
- `src/vs/workbench/contrib/welcomeBanner/browser/`: welcomeBanner.contribution.ts (54)
- `src/vs/workbench/services/clipboard/browser/`: clipboardService.ts (86)
- `src/vs/workbench/services/configurationResolver/browser/`: configurationResolverService.ts (39)
- `src/vs/workbench/services/dialogs/browser/`: fileDialogService.ts (302)
- `src/vs/workbench/services/editor/browser/`: diffEditorOptionsService.ts (74), editorPartWindowBinding.ts (54)
- `src/vs/workbench/services/editor/common/`: diffEditorOptionsService.ts (32)
- `src/vs/workbench/services/encryption/browser/`: encryptionService.ts (35)
- `src/vs/workbench/services/extensionManagement/browser/`: extensionGalleryManifestService.ts (32), extensionsProfileScannerService.ts (27), webExtensionsScannerService.ts (1015)
- `src/vs/workbench/services/extensionManagement/common/`: extensionManagementServerService.ts (68), webExtensionManagementService.ts (345)
- `src/vs/workbench/services/extensions/browser/`: extensionService.ts (362), extensionsScannerService.ts (46), webWorkerFileSystemProvider.ts (62)
- `src/vs/workbench/services/host/browser/`: browserHostService.ts (765)
- `src/vs/workbench/services/imageResize/browser/`: imageResizeService.ts (11)
- `src/vs/workbench/services/integrity/browser/`: integrityService.ts (19)
- `src/vs/workbench/services/keybinding/browser/`: keyboardLayoutService.ts (658)
- `src/vs/workbench/services/localization/browser/`: localeService.ts (157)
- `src/vs/workbench/services/output/common/`: delayedLogChannel.ts (26)
- `src/vs/workbench/services/path/browser/`: pathService.ts (60)
- `src/vs/workbench/services/power/browser/`: powerService.ts (60)
- `src/vs/workbench/services/remote/browser/`: browserRemoteResourceHandler.ts (74)
- `src/vs/workbench/services/request/browser/`: requestService.ts (89)
- `src/vs/workbench/services/search/browser/`: searchService.ts (213)
- `src/vs/workbench/services/search/common/`: fileSystemFileSearchProvider.ts (181)
- `src/vs/workbench/services/secrets/browser/`: secretStorageService.ts (87)
- `src/vs/workbench/services/storage/browser/`: storageService.ts (546)
- `src/vs/workbench/services/themes/browser/`: browserHostColorSchemeService.ts (59)
- `src/vs/workbench/services/tunnel/browser/`: tunnelService.ts (46)
- `src/vs/workbench/services/userDataProfile/browser/media/`: userDataProfileView.css (130)
- `src/vs/workbench/services/userDataProfile/browser/`: userDataProfileStorageService.ts (51)
- `src/vs/workbench/services/workingCopy/browser/`: workingCopyHistoryService.ts (38)
- `src/vs/workbench/services/workspaces/browser/`: workspacesService.ts (214)
- `src/vs/workbench/services/workspaces/common/`: workspaceUtils.ts (17)

## 2. Web version (54 files, 8,323 lines)

Delete the web targets in `build/next/index.ts` first (BUILD-5): it names four of these files.

- `src/vs/code/browser/workbench/`: workbench.ts (633)
- `src/vs/workbench/browser/parts/dialogs/`: dialog.web.contribution.ts (81)
- `src/vs/workbench/browser/`: web.factory.ts (179), web.main.ts (664)
- `src/vs/workbench/contrib/extensions/browser/`: extensions.web.contribution.ts (23)
- `src/vs/workbench/contrib/performance/browser/`: performance.web.contribution.ts (22)
- `src/vs/workbench/contrib/terminal/browser/`: terminal.web.contribution.ts (23)
- `src/vs/workbench/contrib/webview/browser/`: webview.web.contribution.ts (11)
- `src/vs/workbench/services/keybinding/browser/keyboardLayouts/`: cz.win.ts (169), de-swiss.win.ts (170), de.darwin.ts (133), de.linux.ts (188), de.win.ts (169), dk.win.ts (170), dvorak.darwin.ts (132), en-belgian.win.ts (170), en-ext.darwin.ts (132), en-in.win.ts (169), en-intl.darwin.ts (132), en-intl.win.ts (170), en-uk.darwin.ts (131), en-uk.win.ts (170), es-latin.win.ts (170), es.darwin.ts (132), es.linux.ts (188), es.win.ts (169), fr.darwin.ts (133), fr.linux.ts (188), fr.win.ts (169), hu.win.ts (170), it.darwin.ts (132), it.win.ts (169), jp-roman.darwin.ts (132), jp.darwin.ts (132), ko.darwin.ts (132), layout.contribution.darwin.ts (24), layout.contribution.linux.ts (12), layout.contribution.win.ts (29), no.win.ts (170), pl.darwin.ts (132), pl.win.ts (169), pt-br.win.ts (170), pt.darwin.ts (133), pt.win.ts (170), ru.darwin.ts (132), ru.linux.ts (188), ru.win.ts (169), sv.darwin.ts (132), sv.win.ts (172), thai.win.ts (169), tr.win.ts (168), zh-hans.darwin.ts (131)
- `src/vs/workbench/`: workbench.web.main.internal.ts (47), workbench.web.main.ts (149)

## 3. Monaco as a separate package (33 files, 7,932 lines)

`pnpm run compile` type-checks these today, so this needs BUILD-7 first. See `base-and-editor.md`.

- `src/vs/editor/`: editor.api.ts (74), editor.main.ts (17), editor.worker.start.ts (49)
- `src/vs/editor/standalone/browser/`: colorizer.ts (225), standalone-tokens.css (61), standaloneCodeEditor.ts (619), standaloneCodeEditorService.ts (107), standaloneEditor.ts (625), standaloneLanguages.ts (865), standaloneLayoutService.ts (77), standaloneServices.ts (1208), standaloneThemeService.ts (437), standaloneTreeSitterLibraryService.ts (41), standaloneWebWorker.ts (101)
- `src/vs/editor/standalone/browser/iPadShowKeyboard/`: iPadShowKeyboard.css (24), iPadShowKeyboard.ts (103)
- `src/vs/editor/standalone/browser/inspectTokens/`: inspectTokens.css (47), inspectTokens.ts (331)
- `src/vs/editor/standalone/browser/quickAccess/`: standaloneCommandsQuickAccess.ts (86), standaloneGotoLineQuickAccess.ts (93), standaloneGotoSymbolQuickAccess.ts (77), standaloneHelpQuickAccess.ts (16)
- `src/vs/editor/standalone/browser/quickInput/`: standaloneQuickInput.css (64), standaloneQuickInputService.ts (230)
- `src/vs/editor/standalone/browser/referenceSearch/`: standaloneReferenceSearch.ts (41)
- `src/vs/editor/standalone/browser/services/`: standaloneWebWorkerService.ts (52)
- `src/vs/editor/standalone/browser/toggleHighContrast/`: toggleHighContrast.ts (42)
- `src/vs/editor/standalone/common/monarch/`: monarchCommon.ts (244), monarchCompile.ts (595), monarchLexer.ts (917), monarchTypes.ts (149)
- `src/vs/editor/standalone/common/`: standaloneTheme.ts (43), themes.ts (272)

## 4. Command line program (11 files, 1,629 lines)

Waits for the owner: NODE-2 in `node-processes.md`.

- `src/`: bootstrap-cli.ts (15), cli.ts (27)
- `src/vs/base/node/`: nls.ts (230), terminalEncoding.ts (102)
- `src/vs/code/node/`: cli.ts (586), cliArgs.ts (29), cliProcessMain.ts (291)
- `src/vs/platform/environment/node/`: stdin.ts (88), wait.ts (26)
- `src/vs/platform/state/node/`: state.ts (30), stateService.ts (205)
