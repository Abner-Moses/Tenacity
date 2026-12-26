/*---------------------------------------------------------------------------------------------
 *  Copyright (c) Microsoft Corporation. All rights reserved.
 *  Licensed under the MIT License. See License.txt in the project root for license information.
 *--------------------------------------------------------------------------------------------*/

import assert from 'assert';
import { timeout } from '../../../../../base/common/async.js';
import { IChannel, IServerChannel } from '../../../../../base/parts/ipc/common/ipc.js';
import { mock } from '../../../../../base/test/common/mock.js';
import { ensureNoDisposablesAreLeakedInTestSuite } from '../../../../../base/test/common/utils.js';
import { ExtensionGalleryManifestStatus, ExtensionGalleryResourceType, getExtensionGalleryManifestResourceUri } from '../../../../../platform/extensionManagement/common/extensionGalleryManifest.js';
import { ExtensionGalleryManifestIPCService } from '../../../../../platform/extensionManagement/common/extensionGalleryManifestServiceIpc.js';
import { ISharedProcessService } from '../../../../../platform/ipc/electron-browser/services.js';
import { NullLogService } from '../../../../../platform/log/common/log.js';
import { IProductService } from '../../../../../platform/product/common/productService.js';
import { IRemoteAgentService } from '../../../remote/common/remoteAgentService.js';
import { WorkbenchExtensionGalleryManifestService } from '../../electron-browser/extensionGalleryManifestService.js';

suite('WorkbenchExtensionGalleryManifestService', () => {

	const disposables = ensureNoDisposablesAreLeakedInTestSuite();

	test('the shared process gets the product gallery manifest at startup', async () => {
		const productService = new class extends mock<IProductService>() {
			override readonly extensionsGallery = { serviceUrl: 'https://gallery.example.com', controlUrl: '', extensionUrlTemplate: '', resourceUrlTemplate: '', nlsBaseUrl: '' };
		}();
		const channels = new Map<string, IServerChannel<unknown>>();
		const sharedProcess = disposables.add(new ExtensionGalleryManifestIPCService({ registerChannel: (name, channel) => channels.set(name, channel) }, new NullLogService(), productService));
		const received = sharedProcess.getExtensionGalleryManifest();
		await timeout(0);
		assert.strictEqual(sharedProcess.extensionGalleryManifestStatus, ExtensionGalleryManifestStatus.Unavailable);

		const workbench = disposables.add(new WorkbenchExtensionGalleryManifestService(
			productService,
			new class extends mock<IRemoteAgentService>() { override getConnection() { return null; } }(),
			new class extends mock<ISharedProcessService>() {
				override getChannel(name: string): IChannel {
					return new class extends mock<IChannel>() {
						override call<T>(command: string, arg?: unknown): Promise<T> { return channels.get(name)!.call(undefined, command, arg); }
					}();
				}
			}(),
			new NullLogService()));

		const manifest = await received;
		assert.deepStrictEqual(manifest, await workbench.getExtensionGalleryManifest());
		assert.strictEqual(getExtensionGalleryManifestResourceUri(manifest!, ExtensionGalleryResourceType.ExtensionQueryService), 'https://gallery.example.com/extensionquery');
		assert.strictEqual(sharedProcess.extensionGalleryManifestStatus, ExtensionGalleryManifestStatus.Available);
	});
});
