/*---------------------------------------------------------------------------------------------
 *  Copyright (c) Microsoft Corporation. All rights reserved.
 *  Licensed under the MIT License. See License.txt in the project root for license information.
 *--------------------------------------------------------------------------------------------*/

import assert from 'assert';
import { Emitter } from '../../../../../base/common/event.js';
import { URI } from '../../../../../base/common/uri.js';
import { ensureNoDisposablesAreLeakedInTestSuite } from '../../../../../base/test/common/utils.js';
import { FileService } from '../../../../../platform/files/common/fileService.js';
import { ILogService, NullLogService } from '../../../../../platform/log/common/log.js';
import { INativeHostService } from '../../../../../platform/native/common/native.js';
import { IStorageService, StorageScope, StorageTarget, WillSaveStateReason } from '../../../../../platform/storage/common/storage.js';
import { IWorkspaceContextService } from '../../../../../platform/workspace/common/workspace.js';
import { testWorkspace } from '../../../../../platform/workspace/test/common/testWorkspace.js';
import { IEnterWorkspaceResult } from '../../../../../platform/workspaces/common/workspaces.js';
import { workbenchInstantiationService } from '../../../../test/browser/workbenchTestServices.js';
import { TestContextService, TestStorageService } from '../../../../test/common/workbenchTestServices.js';
import { INativeWorkbenchEnvironmentService } from '../../../environment/electron-browser/environmentService.js';
import { IExtensionService } from '../../../extensions/common/extensions.js';
import { HistoryService } from '../../../history/browser/historyService.js';
import { IHostService } from '../../../host/browser/host.js';
import { WorkingCopyBackupService } from '../../../workingCopy/common/workingCopyBackupService.js';
import { NativeWorkspaceEditingService } from '../../electron-browser/workspaceEditingService.js';

class TestBackupService extends WorkingCopyBackupService {
	failure: Error | undefined;

	override async withBackupPathTransition<T>(transition: () => Promise<T>): Promise<T> {
		if (this.failure) {
			throw this.failure;
		}
		return super.withBackupPathTransition(transition);
	}
}

class TestWorkspaceEditingService extends NativeWorkspaceEditingService {
	entered = false;
	failure: Error | undefined;
	onEnter: (() => void) | undefined;
	result: IEnterWorkspaceResult | undefined;

	protected override async doEnterWorkspace() {
		this.entered = true;
		this.onEnter?.();
		if (this.failure) {
			throw this.failure;
		}
		return this.result;
	}
}

suite('NativeWorkspaceEditingService - extension host recovery', () => {
	const store = ensureNoDisposablesAreLeakedInTestSuite();

	function setupServices(remoteAuthority?: string, stopped = true, restartFailure?: Error, inAgentsMode = false, storageFailure?: Error, withHistory?: string[]) {
		const calls: string[] = [];
		const errors: (string | Error)[] = [];
		const fileService = store.add(new FileService(new NullLogService()));
		const backups = store.add(new TestBackupService(undefined, fileService, new NullLogService()));
		const instantiationService = workbenchInstantiationService({
			fileService: () => fileService,
			workingCopyBackupService: () => backups,
		}, store);
		instantiationService.stub(INativeHostService, {});
		instantiationService.stub(ILogService, new class extends NullLogService {
			override error(message: string | Error): void { errors.push(message); }
		}());
		instantiationService.stub(INativeWorkbenchEnvironmentService, { remoteAuthority, userRoamingDataHome: URI.file('/user') });
		instantiationService.stub(IExtensionService, {
			stopExtensionHosts: async () => { calls.push('stop'); return stopped; },
			startExtensionHosts: async () => {
				calls.push('start');
				if (restartFailure) {
					throw restartFailure;
				}
			},
		});
		instantiationService.stub(IHostService, { reload: async () => { calls.push('reload'); } });
		const agentsModeChanged = store.add(new Emitter<boolean>());
		const contextService = instantiationService.get(IWorkspaceContextService) as TestContextService;
		contextService.setWorkspace(testWorkspace(URI.file('/old')));
		const storageService = instantiationService.get(IStorageService) as TestStorageService;
		const leftWorkspaceStorage = new Map<string, string>();
		let historyService: HistoryService | undefined;
		if (withHistory) {
			// A real history on the window's storage, with the given history from before
			storageService.store('history.entries', JSON.stringify(withHistory.map(path => ({ editor: { resource: URI.file(path).toString() } }))), StorageScope.WORKSPACE, StorageTarget.MACHINE);
			historyService = store.add(instantiationService.createInstance(HistoryService));
		}
		// Like the editor window's history contribution, leaving the mode brings back the history from before it
		store.add(agentsModeChanged.event(active => {
			if (!active) {
				calls.push('restoreHistory');
				historyService?.restoreRecentlyOpened();
			}
		}));
		if (storageFailure) {
			instantiationService.stub(IStorageService, 'switch', async () => { throw storageFailure; });
		} else {
			// Like the real storage, a switch saves the state, keeps the data of the left workspace in its own storage
			// and opens the empty storage of the new workspace: preserving the data does not copy it
			instantiationService.stub(IStorageService, 'switch', async (_to: unknown, preserveData: boolean) => {
				calls.push(`switchStorage:${preserveData}`);
				if (withHistory) {
					storageService.testEmitWillSaveState(WillSaveStateReason.NONE);
					for (const target of [StorageTarget.USER, StorageTarget.MACHINE]) {
						for (const key of storageService.keys(StorageScope.WORKSPACE, target)) {
							leftWorkspaceStorage.set(key, storageService.get(key, StorageScope.WORKSPACE)!);
							storageService.remove(key, StorageScope.WORKSPACE);
						}
					}
					contextService.setWorkspace(testWorkspace(URI.file('/new')));
				}
			});
		}
		const service = store.add(instantiationService.createInstance(TestWorkspaceEditingService));
		return { service, backups, calls, errors, contextService, storageService, leftWorkspaceStorage, historyService };
	}

	for (const remoteAuthority of [undefined, 'test-remote']) {
		test(`restarts stopped hosts after a backup drain failure (${remoteAuthority ?? 'local'})`, async () => {
			const { service, backups, calls } = setupServices(remoteAuthority);
			const failure = backups.failure = new Error('backup failed');
			await assert.rejects(service.enterWorkspace(URI.file('/new.code-workspace')), error => error === failure);
			assert.deepStrictEqual({ calls, entered: service.entered }, { calls: ['stop', 'start'], entered: false });
		});
	}

	test('restarts stopped hosts after workspace entry fails', async () => {
		const { service, calls } = setupServices();
		const failure = service.failure = new Error('entry failed');
		await assert.rejects(service.enterWorkspace(URI.file('/new.code-workspace')), error => error === failure);
		assert.deepStrictEqual({ calls, entered: service.entered }, { calls: ['stop', 'start'], entered: true });
	});

	test('preserves the original error if restarting hosts also fails', async () => {
		const restartFailure = new Error('restart failed');
		const { service, backups, calls, errors } = setupServices(undefined, true, restartFailure);
		const failure = backups.failure = new Error('backup failed');
		await assert.rejects(service.enterWorkspace(URI.file('/new.code-workspace')), error => error === failure);
		assert.deepStrictEqual({ calls, errors }, { calls: ['stop', 'start'], errors: [restartFailure] });
	});

	test('does not restart hosts if stopping was vetoed', async () => {
		const { service, calls } = setupServices(undefined, false);
		await service.enterWorkspace(URI.file('/new.code-workspace'));
		assert.deepStrictEqual({ calls, entered: service.entered }, { calls: ['stop'], entered: false });
	});

	for (const remoteAuthority of [undefined, 'test-remote']) {
		test(`preserves successful restart behavior (${remoteAuthority ?? 'local'})`, async () => {
			const { service, calls } = setupServices(remoteAuthority);
			await service.enterWorkspace(URI.file('/new.code-workspace'));
			assert.deepStrictEqual(calls, ['stop', remoteAuthority ? 'reload' : 'start']);
		});
	}

});
