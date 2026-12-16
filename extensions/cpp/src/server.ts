/*---------------------------------------------------------------------------------------------
 *  Copyright (c) Microsoft Corporation. All rights reserved.
 *  Licensed under the MIT License. See License.txt in the project root for license information.
 *--------------------------------------------------------------------------------------------*/
import * as fs from 'node:fs';
import * as path from 'node:path';

export function isExecutable(file: string): boolean {
	try {
		fs.accessSync(file, fs.constants.X_OK);
		return fs.statSync(file).isFile();
	} catch {
		return false;
	}
}

/** The server binary: the setting, then the known locations, then PATH. Returns undefined if none is executable. */
export function findServer(setting: string, known: readonly string[], pathEnv: string | undefined, check = isExecutable, name = 'clangd'): string | undefined {
	if (setting) {
		return check(setting) ? setting : undefined;
	}
	const onPath = (pathEnv ?? '').split(path.delimiter).filter(Boolean).map(dir => path.join(dir, name));
	return [...known, ...onPath].find(check);
}
