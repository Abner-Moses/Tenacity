/*---------------------------------------------------------------------------------------------
 *  Copyright (c) Microsoft Corporation. All rights reserved.
 *  Licensed under the MIT License. See License.txt in the project root for license information.
 *--------------------------------------------------------------------------------------------*/

import assert from 'assert';
import { readFileSync } from 'fs';
import { parse } from '../../../../../base/common/jsonc.js';
import { FileAccess } from '../../../../../base/common/network.js';
import { ensureNoDisposablesAreLeakedInTestSuite } from '../../../../../base/test/common/utils.js';
import { COLOR_THEME_DARK_INITIAL_COLORS, COLOR_THEME_LIGHT_INITIAL_COLORS } from '../../common/workbenchThemeService.js';

suite('Themes - initial colors', () => {

	ensureNoDisposablesAreLeakedInTestSuite();

	function themeColors(file: string): Record<string, string> {
		const theme = parse<{ include?: string; colors?: Record<string, string> }>(readFileSync(FileAccess.asFileUri(`vs/../../extensions/theme-defaults/themes/${file}`).fsPath, 'utf8'));
		return { ...(theme.include ? themeColors(theme.include) : {}), ...theme.colors };
	}

	// They paint the first launch until the theme file is loaded: a difference is a visible flash.
	for (const [file, initial] of [['2026-dark.json', COLOR_THEME_DARK_INITIAL_COLORS], ['2026-light.json', COLOR_THEME_LIGHT_INITIAL_COLORS]] as const) {
		test(`match ${file}`, () => {
			const theme = themeColors(file);
			assert.deepStrictEqual(initial, Object.fromEntries(Object.keys(initial).map(id => [id, theme[id]])));
		});
	}
});
