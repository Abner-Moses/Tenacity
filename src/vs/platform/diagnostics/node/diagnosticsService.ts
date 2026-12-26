/*---------------------------------------------------------------------------------------------
 *  Copyright (c) Microsoft Corporation. All rights reserved.
 *  Licensed under the MIT License. See License.txt in the project root for license information.
 *--------------------------------------------------------------------------------------------*/

import { Schemas } from '../../../base/common/network.js';
import { join } from '../../../base/common/path.js';
import { URI } from '../../../base/common/uri.js';
import { Promises as pfs } from '../../../base/node/pfs.js';
import { IWorkspace } from '../../workspace/common/workspace.js';
import { IDiagnosticsService } from '../common/diagnostics.js';

const IGNORED_FOLDERS = ['node_modules', '.git'];
const MAX_FILES = 20000;

export class DiagnosticsService implements IDiagnosticsService {

	declare readonly _serviceBrand: undefined;

	/** The file extensions of each folder of the workspace, most frequent first. */
	async getWorkspaceFileExtensions(workspace: IWorkspace): Promise<{ extensions: string[] }> {
		const extensions = new Set<string>();
		for (const { uri } of workspace.folders) {
			const folderUri = URI.revive(uri);
			if (folderUri.scheme !== Schemas.file) {
				continue;
			}

			const counts = new Map<string, number>();
			const todo = [folderUri.fsPath];
			let seen = 0;
			while (todo.length && seen < MAX_FILES) {
				const dir = todo.pop()!;
				// Ignore folders that can't be read
				for (const entry of await pfs.readdir(dir, { withFileTypes: true }).catch(() => [])) {
					if (entry.isDirectory()) {
						if (!IGNORED_FOLDERS.includes(entry.name)) {
							todo.push(join(dir, entry.name));
						}
					} else if (seen < MAX_FILES) {
						seen++;
						const index = entry.name.lastIndexOf('.');
						const extension = index >= 0 ? entry.name.substring(index + 1) : '';
						if (extension) {
							counts.set(extension, (counts.get(extension) ?? 0) + 1);
						}
					}
				}
			}

			for (const [extension] of [...counts].sort((a, b) => b[1] - a[1])) {
				extensions.add(extension);
			}
		}
		return { extensions: [...extensions] };
	}
}
