/*---------------------------------------------------------------------------------------------
 *  Copyright (c) Microsoft Corporation. All rights reserved.
 *  Licensed under the MIT License. See License.txt in the project root for license information.
 *--------------------------------------------------------------------------------------------*/
import * as assert from 'node:assert';
import { test } from 'node:test';
import { findServer } from '../server.ts';

const has = (...files: string[]) => (f: string) => files.includes(f);

test('setting wins, and is not replaced by another location when invalid', () => {
	assert.strictEqual(findServer('/s/clangd', ['/k/clangd'], '/p', has('/s/clangd', '/k/clangd')), '/s/clangd');
	assert.strictEqual(findServer('/s/clangd', ['/k/clangd'], '/p', has('/k/clangd')), undefined);
});

test('known location before PATH, then PATH, then not found', () => {
	assert.strictEqual(findServer('', ['/k/clangd'], '/p', has('/k/clangd', '/p/clangd')), '/k/clangd');
	assert.strictEqual(findServer('', ['/k/clangd'], '/a:/p', has('/p/clangd')), '/p/clangd');
	assert.strictEqual(findServer('', ['/k/clangd'], '/a:/p', has()), undefined);
});
