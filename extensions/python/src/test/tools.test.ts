/*---------------------------------------------------------------------------------------------
 *  Copyright (c) Microsoft Corporation. All rights reserved.
 *  Licensed under the MIT License. See License.txt in the project root for license information.
 *--------------------------------------------------------------------------------------------*/
import * as assert from 'assert';
import * as fs from 'fs';
import * as os from 'os';
import * as path from 'path';
import { test } from 'node:test';
import { findBinary, findInterpreters, resolveInterpreter, shellQuote, venvEnv } from '../tools';

function exe(dir: string, name: string): string {
	fs.mkdirSync(dir, { recursive: true });
	const file = path.join(dir, name);
	fs.writeFileSync(file, '#!/bin/sh\n', { mode: 0o755 });
	return file;
}

test('findBinary: setting > tools dir > PATH > not found', () => {
	const root = fs.mkdtempSync(path.join(os.tmpdir(), 'pytools-'));
	const setting = exe(path.join(root, 's'), 'ruff');
	const tools = exe(path.join(root, 't'), 'ruff');
	const onPath = exe(path.join(root, 'p'), 'ruff');
	assert.strictEqual(findBinary('ruff', setting, path.dirname(tools), path.dirname(onPath)), setting);
	assert.strictEqual(findBinary('ruff', '', path.dirname(tools), path.dirname(onPath)), tools);
	assert.strictEqual(findBinary('ruff', '', undefined, path.dirname(onPath)), onPath);
	assert.strictEqual(findBinary('ty', '', path.dirname(tools), path.dirname(onPath)), undefined);
	assert.strictEqual(findBinary('ruff', path.join(root, 'missing'), path.dirname(tools), undefined), undefined);
	assert.strictEqual(findBinary('ruff', 'ruff', path.dirname(tools), undefined), undefined, 'relative setting is rejected');
	fs.rmSync(root, { recursive: true });
});

async function allInterpreters(root: string): Promise<string[]> {
	const paths: string[] = [];
	for await (const i of findInterpreters(root)) {
		paths.push(i.path);
	}
	return paths;
}

test('findInterpreters: .venv first, then other venvs of the workspace', async () => {
	const root = fs.mkdtempSync(path.join(os.tmpdir(), 'pyws-'));
	const py = exe(path.join(root, '.venv', 'bin'), 'python');
	assert.strictEqual((await allInterpreters(root))[0], py);
	const other = exe(path.join(root, '.a', 'bin'), 'python');
	fs.writeFileSync(path.join(root, '.a', 'pyvenv.cfg'), '');
	exe(path.join(root, 'notvenv', 'bin'), 'python');
	assert.deepStrictEqual((await allInterpreters(root)).filter(p => p.startsWith(root)), [py, other]);
	fs.rmSync(root, { recursive: true });
});

test('resolveInterpreter runs uv only without a venv; the full list always asks it', async () => {
	const root = fs.mkdtempSync(path.join(os.tmpdir(), 'pyuv-'));
	const uvPython = exe(path.join(root, 'uv-python'), 'python');
	const uvRan = path.join(root, 'uv-ran');
	fs.writeFileSync(exe(path.join(root, 'bin'), 'uv'), `#!/bin/sh\necho x >> '${uvRan}'\necho '${uvPython}'\n`);
	const oldPath = process.env.PATH;
	process.env.PATH = path.join(root, 'bin');
	try {
		assert.strictEqual(await resolveInterpreter('', root), uvPython);
		assert.ok(fs.existsSync(uvRan));
		fs.rmSync(uvRan);
		const py = exe(path.join(root, '.venv', 'bin'), 'python');
		assert.strictEqual(await resolveInterpreter('', root), py);
		assert.ok(!fs.existsSync(uvRan), 'uv ran although .venv exists');
		assert.deepStrictEqual((await allInterpreters(root)).slice(0, 2), [py, uvPython]);
		assert.strictEqual(await resolveInterpreter('/picked', root), '/picked');
	} finally {
		process.env.PATH = oldPath;
		fs.rmSync(root, { recursive: true });
	}
});

test('venvEnv: activates a venv, ignores a plain interpreter', () => {
	const root = fs.mkdtempSync(path.join(os.tmpdir(), 'pyenv-'));
	const py = exe(path.join(root, '.venv', 'bin'), 'python');
	assert.deepStrictEqual(venvEnv(py, '/usr/bin'), {});
	fs.writeFileSync(path.join(root, '.venv', 'pyvenv.cfg'), '');
	assert.deepStrictEqual(venvEnv(py, '/usr/bin'), { VIRTUAL_ENV: path.join(root, '.venv'), PATH: `${path.join(root, '.venv', 'bin')}${path.delimiter}/usr/bin` });
});

test('shellQuote: survives space, single quote, $ and backtick', () => {
	assert.strictEqual(shellQuote("/a b/it's $x`y`.py"), `'/a b/it'\\''s $x\`y\`.py'`);
	assert.strictEqual(require('child_process').execFileSync('/bin/sh', ['-c', `printf %s ${shellQuote("a b'c$d`e")}`]).toString(), "a b'c$d`e");
});
