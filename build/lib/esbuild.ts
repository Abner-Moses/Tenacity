/*---------------------------------------------------------------------------------------------
 *  Copyright (c) Microsoft Corporation. All rights reserved.
 *  Licensed under the MIT License. See License.txt in the project root for license information.
 *--------------------------------------------------------------------------------------------*/

export type BuildTarget = 'desktop' | 'server' | 'server-web' | 'web';

export function getBootstrapEntryPointsForTarget(target: BuildTarget): string[] {
	switch (target) {
		case 'desktop':
			return ['cli', 'bootstrap-fork'];
		case 'server':
		case 'server-web':
			return ['server-main', 'server-cli', 'bootstrap-fork'];
		case 'web':
			return [];
		default:
			throw new Error(`Unknown target: ${target}`);
	}
}
