/*---------------------------------------------------------------------------------------------
 *  Copyright (c) Microsoft Corporation. All rights reserved.
 *  Licensed under the MIT License. See License.txt in the project root for license information.
 *--------------------------------------------------------------------------------------------*/
// Run: node --test extensions/rust/src/test/serverLookup.test.ts
import assert from 'node:assert/strict';
import { test } from 'node:test';
import { findServer } from '../serverLookup.ts';

const find = (setting: string, exe: string[], rustup?: string | null) =>
	findServer(setting, '/h', '/x:/h/.cargo/bin:/usr/bin', async () => rustup, f => exe.includes(f));

test('setting wins, and a bad setting does not fall back', async () => {
	assert.equal(await find('/s/ra', ['/s/ra', '/h/.cargo/bin/rust-analyzer']), '/s/ra');
	assert.equal(await find('/s/ra', ['/h/.cargo/bin/rust-analyzer']), undefined);
});
test('rustup, then cargo bin, then PATH, then none (rustup missing = null)', async () => {
	assert.equal(await find('', ['/r/ra', '/h/.cargo/bin/rust-analyzer'], '/r/ra'), '/r/ra');
	assert.equal(await find('', ['/h/.cargo/bin/rust-analyzer', '/usr/bin/rust-analyzer'], null), '/h/.cargo/bin/rust-analyzer');
	assert.equal(await find('', ['/usr/bin/rust-analyzer'], null), '/usr/bin/rust-analyzer');
	assert.equal(await find('', [], null), undefined);
});
test('rustup present but component missing: the cargo proxy is skipped', async () => {
	assert.equal(await find('', ['/h/.cargo/bin/rust-analyzer'], undefined), undefined);
	assert.equal(await find('', ['/h/.cargo/bin/rust-analyzer', '/usr/bin/rust-analyzer'], undefined), '/usr/bin/rust-analyzer');
});
