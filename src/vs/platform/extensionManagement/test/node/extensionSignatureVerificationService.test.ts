/*---------------------------------------------------------------------------------------------
 *  Copyright (c) Microsoft Corporation. All rights reserved.
 *  Licensed under the MIT License. See License.txt in the project root for license information.
 *--------------------------------------------------------------------------------------------*/

import assert from 'assert';
import { generateKeyPairSync, sign } from 'crypto';
import { promises } from 'fs';
import { tmpdir } from 'os';
import { join } from '../../../../base/common/path.js';
import { Promises } from '../../../../base/node/pfs.js';
import { zip } from '../../../../base/node/zip.js';
import { ensureNoDisposablesAreLeakedInTestSuite } from '../../../../base/test/common/utils.js';
import { getRandomTestPath } from '../../../../base/test/node/testUtils.js';
import { NullLogService } from '../../../log/common/log.js';
import { ExtensionSignatureVerificationCode } from '../../common/extensionManagement.js';
import { ExtensionSignatureVerificationService } from '../../node/extensionSignatureVerificationService.js';

suite('ExtensionSignatureVerificationService', () => {

	ensureNoDisposablesAreLeakedInTestSuite();

	const { publicKey, privateKey } = generateKeyPairSync('ed25519');
	const vsix = Buffer.from('package');
	let dir: string;

	class TestService extends ExtensionSignatureVerificationService {
		protected override get publicKey() { return publicKey.export({ type: 'spki', format: 'pem' }).toString(); }
	}

	setup(async () => {
		dir = getRandomTestPath(tmpdir(), 'vsctests', 'extensionsignature');
		await promises.mkdir(dir, { recursive: true });
	});

	teardown(() => Promises.rm(dir));

	async function run(service: ExtensionSignatureVerificationService, content: Buffer, entry: string, signature: Buffer) {
		const vsixPath = join(dir, 'a.vsix'), sigPath = join(dir, 'a.sigzip');
		await promises.writeFile(vsixPath, content);
		await zip(sigPath, [{ path: entry, contents: signature }]);
		return (await service.verify('a.b', '1.0.0', vsixPath, sigPath)).code;
	}

	test('accepts only an untouched package signed with the trusted key', async () => {
		const service = new TestService(new NullLogService());
		const signature = sign(null, vsix, privateKey);
		assert.deepStrictEqual([
			await run(service, vsix, '.signature.sig', signature),
			await run(service, Buffer.from('tampered'), '.signature.sig', signature),
			await run(service, vsix, '.signature.sig', Buffer.alloc(0)),
			await run(service, vsix, '.signature.p7s', signature),
			await run(new ExtensionSignatureVerificationService(new NullLogService()), vsix, '.signature.sig', signature),
		], [
			ExtensionSignatureVerificationCode.Success,
			ExtensionSignatureVerificationCode.SignatureIsInvalid,
			ExtensionSignatureVerificationCode.SignatureIsInvalid,
			ExtensionSignatureVerificationCode.SignatureIsMissing,
			ExtensionSignatureVerificationCode.SignatureIsInvalid,
		]);
	});
});
