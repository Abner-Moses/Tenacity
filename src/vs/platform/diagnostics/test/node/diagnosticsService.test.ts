/*---------------------------------------------------------------------------------------------
 *  Copyright (c) Microsoft Corporation. All rights reserved.
 *  Licensed under the MIT License. See License.txt in the project root for license information.
 *--------------------------------------------------------------------------------------------*/

import assert from 'assert';
import * as fs from 'fs';
import { tmpdir } from 'os';
import { join } from '../../../../base/common/path.js';
import { URI } from '../../../../base/common/uri.js';
import { ensureNoDisposablesAreLeakedInTestSuite } from '../../../../base/test/common/utils.js';
import { IWorkspace } from '../../../workspace/common/workspace.js';
import { DiagnosticsService } from '../../node/diagnosticsService.js';

suite('DiagnosticsService', () => {

	ensureNoDisposablesAreLeakedInTestSuite();

	test('getWorkspaceFileExtensions sorts by file count and skips ignored folders', async () => {
		const root = await fs.promises.mkdtemp(join(tmpdir(), 'diagnostics-'));
		try {
			for (const file of ['a.md', 'b.ts', 'src/c.ts', 'src/d.ts', 'src/e.md', 'f.json', 'Makefile', 'node_modules/g.js', '.git/h.pack']) {
				await fs.promises.mkdir(join(root, file, '..'), { recursive: true });
				await fs.promises.writeFile(join(root, file), '');
			}
			const workspace = { folders: [{ uri: URI.file(root) }] } as unknown as IWorkspace;

			assert.deepStrictEqual(await new DiagnosticsService().getWorkspaceFileExtensions(workspace), { extensions: ['ts', 'md', 'json'] });
		} finally {
			await fs.promises.rm(root, { recursive: true, force: true });
		}
	});
});
