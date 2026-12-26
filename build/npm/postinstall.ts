/*---------------------------------------------------------------------------------------------
 *  Copyright (c) Microsoft Corporation. All rights reserved.
 *  Licensed under the MIT License. See License.txt in the project root for license information.
 *--------------------------------------------------------------------------------------------*/

import * as fs from 'fs';
import path from 'path';
import * as child_process from 'child_process';
import { getPnpmCommand } from '../lib/pnpm.ts';

const root = fs.realpathSync.native(path.dirname(path.dirname(import.meta.dirname)));
const pnpm = getPnpmCommand();

function log(dir: string, message: string) {
	if (process.stdout.isTTY) {
		console.log(`\x1b[34m[${dir}]\x1b[0m`, message);
	} else {
		console.log(`[${dir}]`, message);
	}
}

function spawnAsync(command: string, args: string[], opts: child_process.SpawnOptions): Promise<string> {
	return new Promise((resolve, reject) => {
		const child = child_process.spawn(command, args, { ...opts, stdio: ['ignore', 'pipe', 'pipe'] });
		let output = '';
		child.stdout?.on('data', (data: Buffer) => { output += data.toString(); });
		child.stderr?.on('data', (data: Buffer) => { output += data.toString(); });
		child.on('error', reject);
		child.on('close', (code) => {
			if (code !== 0) {
				reject(new Error(`Process exited with code: ${code}\n${output}`));
			} else {
				resolve(output);
			}
		});
	});
}

/**
 * Installs a separate pnpm install root. The install is frozen when the install that runs this
 * script is: in CI (pnpm's default), `pnpm ci` (passed on by the root `.pnpmfile.mjs`), or with
 * `pnpm_config_frozen_lockfile=true` or `PNPM_CONFIG_FROZEN_LOCKFILE=true`. Otherwise it updates an
 * outdated lockfile, also when the outer install is a local `pnpm install --frozen-lockfile`: pnpm
 * doesn't pass that option on to scripts.
 */
async function pnpmInstall(dir: string, env: NodeJS.ProcessEnv): Promise<void> {
	log(dir, 'Installing dependencies...');
	const output = await spawnAsync(pnpm.command, [...pnpm.args, 'install'], { env, cwd: path.join(root, dir), shell: pnpm.shell });
	for (const line of output.trim().split('\n')) {
		log(dir, line);
	}
}

async function main() {
	// build/.pnpmfile.mjs sets the native module build variables: the `nativeBuild` field of
	// build/package.json, the running Node.js version and the host architecture.
	const env: NodeJS.ProcessEnv = { ...process.env };
	if (process.env['CC']) { env['CC'] = 'gcc'; }
	if (process.env['CXX']) { env['CXX'] = 'g++'; }
	if (process.env['CXXFLAGS']) { env['CXXFLAGS'] = ''; }
	if (process.env['LDFLAGS']) { env['LDFLAGS'] = ''; }
	await pnpmInstall('build', env);

	child_process.execSync('git config pull.rebase merges');
}

main().catch(err => {
	console.error(err);
	process.exit(1);
});
