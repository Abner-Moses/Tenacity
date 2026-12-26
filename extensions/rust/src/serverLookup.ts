/*---------------------------------------------------------------------------------------------
 *  Copyright (c) Microsoft Corporation. All rights reserved.
 *  Licensed under the MIT License. See License.txt in the project root for license information.
 *--------------------------------------------------------------------------------------------*/
import * as fs from 'node:fs';
import * as path from 'node:path';

export interface LookupEnv {
	readonly home: string;
	readonly pathEnv: string;
	/** `rustup which rust-analyzer`: the path, undefined if rustup says it is not installed, null if rustup is missing. */
	rustupWhich(): Promise<string | undefined | null>;
	isExecutable(file: string): boolean;
}

export function isExecutable(file: string): boolean {
	try {
		fs.accessSync(file, fs.constants.X_OK);
		return fs.statSync(file).isFile();
	} catch {
		return false;
	}
}

/**
 * Setting, then `rustup which`, then ~/.cargo/bin, then PATH. Returns undefined if none is executable.
 * ~/.cargo/bin/rust-analyzer is a rustup proxy that exists even when the component is not installed,
 * so when rustup is present and says "not installed" that proxy is skipped.
 */
export async function findServer(setting: string, env: LookupEnv): Promise<string | undefined> {
	if (setting) {
		return env.isExecutable(setting) ? setting : undefined;
	}
	const viaRustup = await env.rustupWhich();
	if (viaRustup && env.isExecutable(viaRustup)) {
		return viaRustup;
	}
	const proxy = path.join(env.home, '.cargo', 'bin', 'rust-analyzer');
	const candidates = [proxy, ...env.pathEnv.split(path.delimiter).filter(Boolean).map(dir => path.join(dir, 'rust-analyzer'))];
	return candidates.find(c => !(viaRustup === undefined && c === proxy) && env.isExecutable(c));
}
