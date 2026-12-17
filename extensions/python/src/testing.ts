/*---------------------------------------------------------------------------------------------
 *  Copyright (c) Microsoft Corporation. All rights reserved.
 *  Licensed under the MIT License. See License.txt in the project root for license information.
 *--------------------------------------------------------------------------------------------*/
import * as fs from 'fs';
import * as os from 'os';
import * as path from 'path';
import { execFile } from 'child_process';
import * as vscode from 'vscode';
import { nodeKey, parseCollect, parseJunit, splitNodeId } from './pytest';
import { resolveInterpreter } from './tools';

interface Meta { folder: string; nodeid: string }

function run(python: string, args: string[], cwd: string, token?: vscode.CancellationToken): Promise<{ stdout: string; err?: Error }> {
	return new Promise(resolve => {
		const child = execFile(python, ['-m', 'pytest', ...args], { cwd, maxBuffer: 64 << 20 }, (err, stdout) => resolve({ stdout, err: err ?? undefined }));
		const sub = token?.onCancellationRequested(() => child.kill());
		child.on('close', () => sub?.dispose());
	});
}

export function registerTesting(context: vscode.ExtensionContext, getInterpreter: () => string): void {
	const log = vscode.window.createOutputChannel('Python Tests');
	const ctrl = vscode.tests.createTestController('tenacity.python.pytest', 'Pytest');
	const meta = new WeakMap<vscode.TestItem, Meta>();
	context.subscriptions.push(ctrl, log);

	const discover = async () => {
		const folders = vscode.workspace.workspaceFolders ?? [];
		const tree = new Map<string, vscode.TestItem>();
		const roots: vscode.TestItem[] = [];
		const add = (parent: vscode.TestItemCollection | undefined, id: string, label: string, folder: string, nodeid: string, uri?: vscode.Uri) => {
			let item = tree.get(id);
			if (!item) {
				item = ctrl.createTestItem(id, label, uri);
				meta.set(item, { folder, nodeid });
				parent ? parent.add(item) : roots.push(item);
				tree.set(id, item);
			}
			return item;
		};
		for (const f of folders) {
			const py = await resolveInterpreter(getInterpreter(), f.uri.fsPath);
			const { stdout, err } = await run(py, ['--collect-only', '--verbosity=-1', `--rootdir=${f.uri.fsPath}`], f.uri.fsPath);
			if (err) {
				// partial collection errors still give some ids; keep the reason visible
				log.appendLine(`pytest exited with an error in ${f.uri.fsPath}:\n${stdout.trim().split('\n').slice(-15).join('\n')}`);
			}
			const ids = parseCollect(stdout);
			if (!ids.length) {
				log.appendLine(`pytest: nothing collected in ${f.uri.fsPath}${err ? ` (${err.message.split('\n')[0]})` : ''}`);
				continue;
			}
			for (const id of ids) {
				const { file, classes, fn } = splitNodeId(id);
				const fileUri = vscode.Uri.joinPath(f.uri, file);
				let parent = add(undefined, `${f.uri.fsPath}\0${file}`, file, f.uri.fsPath, file, fileUri);
				let nodeid = file;
				for (const c of classes) {
					nodeid += '::' + c;
					parent = add(parent.children, `${f.uri.fsPath}\0${nodeid}`, c, f.uri.fsPath, nodeid, fileUri);
				}
				add(parent.children, `${f.uri.fsPath}\0${id}`, fn, f.uri.fsPath, id, fileUri);
			}
		}
		ctrl.items.replace(roots);
	};
	let busy: Promise<void> = Promise.resolve();
	const rediscover = () => busy = busy.then(discover).catch(e => log.appendLine(`pytest discovery failed: ${e}`));
	// 10 saves in a row collect once: the watcher waits 300 ms for quiet
	let timer: ReturnType<typeof setTimeout> | undefined;
	const rediscoverSoon = () => { clearTimeout(timer); timer = setTimeout(rediscover, 300); };
	context.subscriptions.push({ dispose: () => clearTimeout(timer) });

	ctrl.resolveHandler = () => rediscover();
	ctrl.refreshHandler = () => rediscover();

	const watcher = vscode.workspace.createFileSystemWatcher('**/{test_*.py,*_test.py}');
	context.subscriptions.push(watcher, watcher.onDidChange(rediscoverSoon), watcher.onDidCreate(rediscoverSoon), watcher.onDidDelete(rediscoverSoon));

	ctrl.createRunProfile('Run', vscode.TestRunProfileKind.Run, async (request, token) => {
		const testRun = ctrl.createTestRun(request);
		const byFolder = new Map<string, vscode.TestItem[]>();
		// shortcut: request.exclude is only checked against top-level items, upgrade when nested exclusion matters.
		const roots = request.include ?? [...ctrl.items].map(([, i]) => i);
		for (const item of roots) {
			const m = meta.get(item);
			if (m && !request.exclude?.includes(item)) {
				byFolder.set(m.folder, [...(byFolder.get(m.folder) ?? []), item]);
			}
		}
		for (const [folder, items] of byFolder) {
			if (token.isCancellationRequested) {
				break;
			}
			const leaves = new Map<string, vscode.TestItem>();
			const collect = (i: vscode.TestItem) => i.children.size ? i.children.forEach(collect) : leaves.set(nodeKey(meta.get(i)!.nodeid), i);
			items.forEach(collect);
			leaves.forEach(i => testRun.started(i));
			const py = await resolveInterpreter(getInterpreter(), folder);
			const xml = path.join(fs.mkdtempSync(path.join(os.tmpdir(), 'tenacity-pytest-')), 'report.xml');
			try {
				const { stdout, err } = await run(py, ['-q', `--rootdir=${folder}`, `--junitxml=${xml}`, '--', ...items.map(i => meta.get(i)!.nodeid)], folder, token);
				testRun.appendOutput(stdout.replace(/\r?\n/g, '\r\n'));
				const results = fs.existsSync(xml) ? parseJunit(fs.readFileSync(xml, 'utf8')) : [];
				// shortcut: a parametrized id containing "::" can't be run on its own (pytest splits on "::").
				for (const r of results) {
					const item = leaves.get(r.key);
					if (!item) {
						continue;
					}
					leaves.delete(r.key);
					if (r.outcome === 'passed') {
						testRun.passed(item);
					} else if (r.outcome === 'skipped') {
						testRun.skipped(item);
					} else {
						(r.outcome === 'failed' ? testRun.failed : testRun.errored).call(testRun, item, new vscode.TestMessage(r.message ?? r.outcome));
					}
				}
				leaves.forEach(i => testRun.errored(i, new vscode.TestMessage(token.isCancellationRequested ? 'cancelled' : `no result${err ? `: ${err.message.split('\n')[0]}` : ''}`)));
			} catch (e) {
				leaves.forEach(i => testRun.errored(i, new vscode.TestMessage(String(e))));
			} finally {
				fs.rmSync(path.dirname(xml), { recursive: true, force: true });
			}
		}
		testRun.end();
	}, true);
}
