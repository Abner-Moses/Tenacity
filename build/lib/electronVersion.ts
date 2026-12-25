/*---------------------------------------------------------------------------------------------
 *  Copyright (c) Microsoft Corporation. All rights reserved.
 *  Licensed under the MIT License. See License.txt in the project root for license information.
 *--------------------------------------------------------------------------------------------*/

import path from 'path';
import { readNativeBuildConfig } from '../npm/pnpm/nativeBuildEnv.ts';

const root = path.dirname(path.dirname(import.meta.dirname));

/**
 * The Electron version that the product ships, and its build in Microsoft's internal feeds: the
 * `target` and `msBuildId` of the `nativeBuild` field of the root `package.json`.
 */
export interface ElectronVersion {
	readonly electronVersion: string;
	readonly msBuildId: string;
}

export function getElectronVersion(rootDir: string = root): ElectronVersion {
	const config = readNativeBuildConfig(rootDir);
	if (config?.runtime !== 'electron' || !config.target || !config.msBuildId) {
		throw new Error(`The nativeBuild field of ${path.join(rootDir, 'package.json')} must have the runtime "electron", a target and an msBuildId.`);
	}
	return { electronVersion: config.target, msBuildId: config.msBuildId };
}
