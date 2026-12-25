/*---------------------------------------------------------------------------------------------
 *  Copyright (c) Microsoft Corporation. All rights reserved.
 *  Licensed under the MIT License. See License.txt in the project root for license information.
 *--------------------------------------------------------------------------------------------*/

// `pnpmfile` in pnpm-workspace.yaml selects this file. pnpm only loads JavaScript pnpmfiles; the
// hooks are in TypeScript. They pass the `nativeBuild` field of package.json as npm_config_*
// variables to every dependency install script, and pass the frozen lockfile of `pnpm ci` on to
// the separate install roots. See build/npm/pnpm/nativeBuildEnv.ts.
import fs from 'fs';
import { createNativeBuildHooks } from './build/npm/pnpm/nativeBuildEnv.ts';

const upstream = createNativeBuildHooks(import.meta.dirname, { exportFrozenLockfileOfCi: true });

// Tenacity: native addons run in plain Node (.nvmrc), not Electron (docs/WORKAROUNDS.md W16).
// shortcut: package.json#nativeBuild stays "electron" (preinstall headers and electron.d.ts types read it);
// set it to node and drop this override once electron-main and its types are gone.
export const hooks = {
	updateConfig: config => {
		const result = upstream.updateConfig(config);
		return {
			...result,
			extraEnv: {
				...result.extraEnv,
				npm_config_runtime: 'node',
				npm_config_target: fs.readFileSync(new URL('.nvmrc', import.meta.url), 'utf8').trim(),
				npm_config_disturl: 'https://nodejs.org/dist',
				npm_config_ms_build_id: '',
				npm_config_force_process_config: process.platform === 'darwin' ? 'true' : '',
			},
		};
	},
};
