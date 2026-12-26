/*---------------------------------------------------------------------------------------------
 *  Copyright (c) Microsoft Corporation. All rights reserved.
 *  Licensed under the MIT License. See License.txt in the project root for license information.
 *--------------------------------------------------------------------------------------------*/

export interface IVersion {
	major: number;
	minor: number;
	patch: number;
}

/**
 * Parses a version string in the format "major.minor.patch" and returns an object with the components.
 */
export function tryParseVersion(version: string | undefined): IVersion | undefined {
	if (version === undefined) {
		return undefined;
	}

	const match = /^(\d{1,10})\.(\d{1,10})\.(\d{1,10})/.exec(version);
	if (!match) {
		return undefined;
	}

	try {
		return {
			major: parseInt(match[1]),
			minor: parseInt(match[2]),
			patch: parseInt(match[3])
		};
	} catch {
		return undefined;
	}
}
