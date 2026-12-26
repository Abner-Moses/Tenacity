/*---------------------------------------------------------------------------------------------
 *  Copyright (c) Microsoft Corporation. All rights reserved.
 *  Licensed under the MIT License. See License.txt in the project root for license information.
 *--------------------------------------------------------------------------------------------*/
import * as fs from 'fs';
import * as path from 'path';
import { execFile } from 'child_process';

function isExecutable(file: string): boolean {
	try {
		fs.accessSync(file, fs.constants.X_OK);
		return fs.statSync(file).isFile();
	} catch {
		return false;
	}
}

/** Server binary lookup: the setting, then the bundled tools dir, then PATH. Returns undefined if none is executable. */
export function findBinary(name: string, settingPath: string, toolsDir: string | undefined, pathEnv: string | undefined): string | undefined {
	if (settingPath) {
		return path.isAbsolute(settingPath) && isExecutable(settingPath) ? settingPath : undefined;
	}
	const dirs = [...(toolsDir ? [toolsDir] : []), ...(pathEnv ?? '').split(path.delimiter).filter(Boolean)];
	return dirs.map(d => path.join(d, name)).find(isExecutable);
}

export interface Interpreter { label: string; path: string }

function uvPythonFind(cwd: string | undefined): Promise<string | undefined> {
	return new Promise(resolve => execFile('uv', ['python', 'find'], { cwd, timeout: 5000 }, (err, stdout) => resolve(err ? undefined : stdout.trim() || undefined)));
}

/** Names of the venv folders directly in `root`. */
function venvsIn(root: string): string[] {
	try {
		return fs.readdirSync(root).filter(name => fs.existsSync(path.join(root, name, 'pyvenv.cfg')));
	} catch {
		return [];
	}
}

/** Interpreters worth offering: workspace venvs, `uv python find`, Homebrew, system. */
// shortcut: no conda/pyenv discovery, add when asked (docs/PYTHON.md lists them).
export async function discoverInterpreters(workspaceRoot: string | undefined): Promise<Interpreter[]> {
	const found: Interpreter[] = [];
	const add = (label: string, p: string | undefined) => {
		if (p && isExecutable(p) && !found.some(f => f.path === p)) {
			found.push({ label, path: p });
		}
	};
	if (workspaceRoot) {
		for (const venv of new Set(['.venv', 'venv', ...venvsIn(workspaceRoot)])) {
			add(`${venv} (workspace)`, path.join(workspaceRoot, venv, 'bin', 'python'));
		}
	}
	add('uv', await uvPythonFind(workspaceRoot));
	add('Homebrew', '/opt/homebrew/bin/python3');
	add('System', '/usr/bin/python3');
	return found;
}

export async function resolveInterpreter(selected: string | undefined, folder?: string): Promise<string> {
	return selected || (await discoverInterpreters(folder))[0]?.path || 'python3';
}

/** Env that "activates" the venv containing `interpreter` (`<venv>/bin/python`): VIRTUAL_ENV plus `<venv>/bin` first on PATH. */
// shortcut: only detects a venv by pyvenv.cfg next to bin/, no conda envs.
export function venvEnv(interpreter: string, pathEnv: string | undefined): Record<string, string> {
	const bin = path.dirname(interpreter);
	const venv = path.dirname(bin);
	if (!fs.existsSync(path.join(venv, 'pyvenv.cfg'))) {
		return {};
	}
	return { VIRTUAL_ENV: venv, PATH: [bin, ...(pathEnv ?? '').split(path.delimiter).filter(Boolean)].join(path.delimiter) };
}

/** Single-quotes `s` for a POSIX shell (zsh, bash, fish). */
// shortcut: macOS only, POSIX quoting; Windows needs its own quoting
export function shellQuote(s: string): string {
	return `'${s.replace(/'/g, `'\\''`)}'`;
}

/** F5 with no launch.json gives an empty config: make it "Current File". Pure, so it is unit-tested. */
// eslint-disable-next-line @typescript-eslint/no-explicit-any
type DebugConfig = { type: string; name: string; request: string; [key: string]: any };
export function fillConfig(config: DebugConfig, activeLanguage: string | undefined, python: string): DebugConfig | undefined {
	const filled = { ...config };
	if (!filled.type && !filled.request && !filled.name) {
		if (activeLanguage !== 'python') {
			return undefined;
		}
		Object.assign(filled, { type: 'python', request: 'launch', name: 'Python: Current File', program: '${file}', console: 'integratedTerminal' });
	}
	filled.python ||= python;
	return filled;
}
