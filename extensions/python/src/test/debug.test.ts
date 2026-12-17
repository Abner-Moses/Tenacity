/*---------------------------------------------------------------------------------------------
 *  Copyright (c) Microsoft Corporation. All rights reserved.
 *  Licensed under the MIT License. See License.txt in the project root for license information.
 *--------------------------------------------------------------------------------------------*/
import * as assert from 'assert';
import { test } from 'node:test';
import { fillConfig } from '../tools';

test('fillConfig: empty config becomes Current File for a python editor', () => {
	const c = fillConfig({} as never, 'python', '/py');
	assert.deepStrictEqual([c?.type, c?.program, c?.python, c?.console], ['python', '${file}', '/py', 'integratedTerminal']);
});

test('fillConfig: empty config without a python editor is refused', () => {
	assert.strictEqual(fillConfig({} as never, 'typescript', '/py'), undefined);
});

test('fillConfig: explicit config keeps its values and python wins', () => {
	const c = fillConfig({ type: 'python', request: 'launch', name: 'x', program: 'a.py', python: '/mine' }, undefined, '/py');
	assert.deepStrictEqual([c?.program, c?.python], ['a.py', '/mine']);
	assert.strictEqual(fillConfig({ type: 'python', request: 'launch', name: 'x' }, undefined, '/py')?.python, '/py');
});
