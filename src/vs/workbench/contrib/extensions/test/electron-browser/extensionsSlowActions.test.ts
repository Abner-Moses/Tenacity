/*---------------------------------------------------------------------------------------------
 *  Copyright (c) Microsoft Corporation. All rights reserved.
 *  Licensed under the MIT License. See License.txt in the project root for license information.
 *--------------------------------------------------------------------------------------------*/

import assert from 'assert';
import { URI } from '../../../../../base/common/uri.js';
import { upcastPartial } from '../../../../../base/test/common/mock.js';
import { ensureNoDisposablesAreLeakedInTestSuite } from '../../../../../base/test/common/utils.js';
import { IDialogService } from '../../../../../platform/dialogs/common/dialogs.js';
import { IExtensionDescription } from '../../../../../platform/extensions/common/extensions.js';
import { IFileService, IFileStatWithMetadata } from '../../../../../platform/files/common/files.js';
import { TestInstantiationService } from '../../../../../platform/instantiation/test/common/instantiationServiceMock.js';
import { INativeHostService } from '../../../../../platform/native/common/native.js';
import { IOpenerService } from '../../../../../platform/opener/common/opener.js';
import { IProductService } from '../../../../../platform/product/common/productService.js';
import { INativeWorkbenchEnvironmentService } from '../../../../services/environment/electron-browser/environmentService.js';
import { IExtensionHostProfile, nullExtensionDescription } from '../../../../services/extensions/common/extensions.js';
import { createSlowExtensionAction } from '../../electron-browser/extensionsSlowActions.js';


suite('ExtensionsSlowActions', () => {
	const store = ensureNoDisposablesAreLeakedInTestSuite();
	const profile: IExtensionHostProfile = {
		startTime: 0, endTime: 1, deltas: [], ids: [],
		data: { nodes: [], startTime: 0, endTime: 1, samples: [], timeDeltas: [] },
		getAggregatedTimes: () => new Map(),
	};

	async function createAction(extension: Partial<IExtensionDescription>) {
		const instantiationService = store.add(new TestInstantiationService());
		const written: string[] = [];
		const opened: string[] = [];
		instantiationService.stub(IDialogService, { info: async () => { } });
		instantiationService.stub(IOpenerService, { open: async (target: URI | string) => { opened.push(target.toString(true)); return true; } });
		instantiationService.stub(IProductService, { version: '1.0.0' });
		instantiationService.stub(INativeHostService, { getOSProperties: async () => ({ type: 'Darwin', arch: 'arm64', release: '1', platform: 'darwin', cpus: [] }) });
		instantiationService.stub(INativeWorkbenchEnvironmentService, upcastPartial<INativeWorkbenchEnvironmentService>({ tmpDir: URI.file('/tmp') }));
		instantiationService.stub(IFileService, upcastPartial<IFileService>({ writeFile: async resource => { written.push(resource.path); return upcastPartial<IFileStatWithMetadata>({}); } }));
		const action = await instantiationService.invokeFunction(createSlowExtensionAction, { ...nullExtensionDescription, ...extension }, profile);
		if (action) {
			store.add(action);
		}
		return { action, written, opened };
	}

	for (const { name, extension, repo } of [
		{ name: 'issue URL', extension: { bugs: { url: 'https://github.com/owner/repo/issues' } }, repo: 'owner/repo' },
		{ name: 'repository URL when no issue URL is supplied', extension: { repository: { url: 'https://github.com/owner/other' } }, repo: 'owner/other' },
	]) {
		test(`saves the profile and opens a new report from the ${name}`, async () => {
			const { action, written, opened } = await createAction(extension);
			await action?.run();
			assert.deepStrictEqual({ actionId: action?.id, written, opened: opened.map(url => URI.parse(url).path.replace(/^\/+/, '')) }, {
				actionId: 'report.slow',
				written: [`/tmp/${nullExtensionDescription.identifier.value}-unresponsive.cpuprofile.txt`],
				opened: [`${repo}/issues/new/`],
			});
		});
	}

	test('offers no action for an unsupported issue tracker', async () => {
		const { action } = await createAction({ bugs: { url: 'https://example.com/owner/repo/issues' } });
		assert.strictEqual(action, undefined);
	});
});
