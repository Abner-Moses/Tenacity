/*---------------------------------------------------------------------------------------------
 *  Copyright (c) Microsoft Corporation. All rights reserved.
 *  Licensed under the MIT License. See License.txt in the project root for license information.
 *--------------------------------------------------------------------------------------------*/

import path from 'path';
import { execSync } from 'child_process';

const root = path.join(import.meta.dirname, '..', '..');

/**
 * Get the ISO date for the build. Uses the git commit date of HEAD
 * so that independent builds on different machines produce the same
 * timestamp (required for deterministic builds, e.g. macOS Universal).
 */
export function getGitCommitDate(): string {
	try {
		return execSync('git log -1 --format=%cI HEAD', { cwd: root, encoding: 'utf8' }).trim();
	} catch {
		return new Date().toISOString();
	}
}
