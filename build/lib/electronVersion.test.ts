/*---------------------------------------------------------------------------------------------
 *  Copyright (c) Microsoft Corporation. All rights reserved.
 *  Licensed under the MIT License. See License.txt in the project root for license information.
 *--------------------------------------------------------------------------------------------*/

import assert from 'assert';
import * as fs from 'fs/promises';
import * as os from 'os';
import * as path from 'path';
import { suite, test } from 'node:test';
import { getElectronVersion } from './electronVersion.ts';
import { getServerNodeVersion } from './node.ts';

async function writeNativeBuild(repoRoot: string): Promise<void> {
	await fs.writeFile(path.join(repoRoot, 'package.json'), JSON.stringify({
		nativeBuild: { runtime: 'electron', target: '42.9.3', disturl: 'https://electronjs.org/headers', msBuildId: 'test' },
	}));
}

suite('Runtime versions', () => {
	test('reads the Electron and server Node.js versions from the nativeBuild field', async () => {
		const repoRoot = await fs.mkdtemp(path.join(os.tmpdir(), 'vscode-runtime-versions-'));
		try {
			await writeNativeBuild(repoRoot);
			await fs.mkdir(path.join(repoRoot, 'remote'));
			await fs.writeFile(path.join(repoRoot, 'remote', 'package.json'), JSON.stringify({
				nativeBuild: { runtime: 'node', target: '24.22.1', disturl: 'https://nodejs.org/dist', msBuildId: '488038' },
			}));
			assert.deepStrictEqual([getElectronVersion(repoRoot), getServerNodeVersion(repoRoot)], [
				{ electronVersion: '42.9.3', msBuildId: 'test' },
				{ nodeVersion: '24.22.1', internalNodeVersion: '488038' },
			]);
		} finally {
			await fs.rm(repoRoot, { recursive: true, force: true });
		}
	});

	test('rejects a missing or invalid nativeBuild field', async () => {
		const repoRoot = await fs.mkdtemp(path.join(os.tmpdir(), 'vscode-runtime-versions-'));
		try {
			const messages: string[] = [];
			for (const nativeBuild of [undefined, { runtime: 'node', target: '24.22.1', disturl: 'https://nodejs.org/dist', msBuildId: '1' }, { runtime: 'electron', target: 43, disturl: 'x' }, { runtime: 'electron', disturl: 'x', ms_build_id: '1' }]) {
				await fs.writeFile(path.join(repoRoot, 'package.json'), JSON.stringify({ nativeBuild }));
				assert.throws(() => getElectronVersion(repoRoot), (error: Error) => { messages.push(error.message.replace(repoRoot, '<root>')); return true; });
			}
			assert.deepStrictEqual(messages, [
				`The nativeBuild field of ${path.join('<root>', 'package.json')} must have the runtime "electron", a target and an msBuildId.`,
				`The nativeBuild field of ${path.join('<root>', 'package.json')} must have the runtime "electron", a target and an msBuildId.`,
				`Invalid nativeBuild field in ${path.join('<root>', 'package.json')}: "target" must be a string. See NativeBuildConfig in build/npm/pnpm/nativeBuildEnv.ts.`,
				`Invalid nativeBuild field in ${path.join('<root>', 'package.json')}: unknown property "ms_build_id". See NativeBuildConfig in build/npm/pnpm/nativeBuildEnv.ts.`,
			]);
		} finally {
			await fs.rm(repoRoot, { recursive: true, force: true });
		}
	});
});
