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

/**
 * Setting, then rustup, then ~/.cargo/bin, then PATH. Returns undefined if none is executable.
 * `rustupWhich` answers with the path, undefined if the component is not installed, or null if there is no rustup.
 * ~/.cargo/bin/rust-analyzer is a rustup proxy that exists even when the component is not installed,
 * so when rustup says "not installed" that proxy is skipped.
 */
export async function findServer(setting: string, home: string, pathEnv: string, rustupWhich: () => Promise<string | undefined | null>, check = isExecutable): Promise<string | undefined> {
	if (setting) {
		return check(setting) ? setting : undefined;
	}
	const proxy = path.join(home, '.cargo', 'bin', 'rust-analyzer');
	const onPath = pathEnv.split(path.delimiter).filter(Boolean).map(dir => path.join(dir, 'rust-analyzer'));
	const viaRustup = await rustupWhich();
	const candidates = viaRustup === undefined ? onPath.filter(c => c !== proxy) : [...(viaRustup ? [viaRustup] : []), proxy, ...onPath];
	return candidates.find(check);
}
