/*---------------------------------------------------------------------------------------------
 *  Copyright (c) Microsoft Corporation. All rights reserved.
 *  Licensed under the MIT License. See License.txt in the project root for license information.
 *--------------------------------------------------------------------------------------------*/
import * as assert from 'assert';
import { test } from 'node:test';
import { nodeKey, parseCollect, parseJunit, splitNodeId } from '../pytest';

test('parseCollect: ids up to the blank line, ignores noise', () => {
	const out = 'warn: x\ntests/test_a.py::test_ok\ntests/test_a.py::TestC::test_m\ntests/test_a.py::test_p[1-2]\ntests/test_a.py::test_q[a::b]\n\n4 tests collected in 0.01s\n';
	assert.deepStrictEqual(parseCollect(out), ['tests/test_a.py::test_ok', 'tests/test_a.py::TestC::test_m', 'tests/test_a.py::test_p[1-2]', 'tests/test_a.py::test_q[a::b]']);
	assert.deepStrictEqual(parseCollect('\nno tests collected in 0.00s\n'), []);
});

test('splitNodeId / nodeKey', () => {
	assert.deepStrictEqual(splitNodeId('t/test_a.py::C::f[x::y]'), { file: 't/test_a.py', classes: ['C'], fn: 'f[x::y]' });
	assert.strictEqual(nodeKey('t/test_a.py::C::f[x]'), 't.test_a.C::f[x]');
	assert.strictEqual(nodeKey('test_a.py::f'), 'test_a::f');
});

test('parseJunit: pass, fail, error, skip, entities', () => {
	const xml = `<?xml version="1.0"?><testsuites><testsuite><testcase classname="test_a" name="test_ok" time="0.0" />
<testcase classname="test_a" name="test_bad"><failure message="assert 1 == 2">def test_bad(): &lt;x&gt;</failure></testcase>
<testcase classname="test_a.C" name="test_p[a&amp;b]"><error message="boom &quot;q&quot; &#39;s&#39;">tb</error></testcase>
<testcase classname="test_a" name="test_s"><skipped type="pytest.skip" message="nope" /></testcase></testsuite></testsuites>`;
	assert.deepStrictEqual(parseJunit(xml), [
		{ key: 'test_a::test_ok', outcome: 'passed' },
		{ key: 'test_a::test_bad', outcome: 'failed', message: 'assert 1 == 2' },
		{ key: 'test_a.C::test_p[a&b]', outcome: 'errored', message: 'boom "q" \'s\'' },
		{ key: 'test_a::test_s', outcome: 'skipped', message: 'nope' },
	]);
});
