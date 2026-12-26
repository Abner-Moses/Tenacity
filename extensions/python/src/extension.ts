/*---------------------------------------------------------------------------------------------
 *  Copyright (c) Microsoft Corporation. All rights reserved.
 *  Licensed under the MIT License. See License.txt in the project root for license information.
 *--------------------------------------------------------------------------------------------*/
import * as vscode from 'vscode';
import { LanguageClient, LanguageClientOptions } from 'vscode-languageclient/node';
import { runFile } from './runFile';
import { registerDebug } from './debug';
import { findBinary, findInterpreters } from './tools';
import { registerTesting } from './testing';

const INTERPRETER_KEY = 'python.interpreter';
const INSTALL_HINT = 'Install Ruff and ty with: uv tool install ruff ty';

let clients: LanguageClient[] = [];

function config(): vscode.WorkspaceConfiguration {
	return vscode.workspace.getConfiguration('tenacity.python');
}

function currentInterpreter(context: vscode.ExtensionContext): string {
	return context.workspaceState.get<string>(INTERPRETER_KEY) || config().get<string>('interpreter', '');
}

/** What only ty needs to know: whether the folder is trusted, and the picked interpreter (through its `ty` settings section). */
function tyOptions(interpreter: string): LanguageClientOptions {
	return {
		initializationOptions: { untrustedWorkspace: !vscode.workspace.isTrusted },
		middleware: interpreter ? {
			workspace: {
				// `configuration.environment.python` selects the interpreter.
				// Source: docs/reference/editor-settings.md and docs/python-version.md in github.com/astral-sh/ty.
				configuration: async (params, token, next) => {
					const result = await next(params, token);
					return result instanceof Error ? result : params.items.map((item, i) => item.section === 'ty' ? { configuration: { environment: { python: interpreter } } } : result[i]);
				}
			}
		} : undefined
	};
}

async function startServer(context: vscode.ExtensionContext, id: string, name: string, binary: string, settingPath: string, args: string[], options?: LanguageClientOptions): Promise<LanguageClient | undefined> {
	const command = findBinary(binary, settingPath, process.env.TENACITY_TOOLS_DIR, process.env.PATH);
	if (!command) {
		const key = `python.hideNotFound.${binary}`;
		if (!context.globalState.get<boolean>(key)) {
			vscode.window.showInformationMessage(`Python: ${binary} was not found. ${INSTALL_HINT}`, 'Don\'t show again')
				.then(choice => choice && context.globalState.update(key, true));
		}
		return undefined;
	}
	const client = new LanguageClient(id, name, { command, args, options: { cwd: vscode.workspace.workspaceFolders?.[0]?.uri.fsPath } }, {
		documentSelector: [{ scheme: 'file', language: 'python' }, { scheme: 'untitled', language: 'python' }],
		...options
	});
	try {
		await client.start();
		return client;
	} catch (e) {
		vscode.window.showErrorMessage(`Python: ${name} failed to start: ${e instanceof Error ? e.message : e}`);
		return undefined;
	}
}

async function stopAll(): Promise<void> {
	const old = clients;
	clients = [];
	await Promise.all(old.map(c => c.stop().catch(() => undefined)));
}

async function startAll(context: vscode.ExtensionContext): Promise<void> {
	await stopAll();
	const cfg = config();
	const started: (LanguageClient | undefined)[] = [];
	if (cfg.get<boolean>('ruff.enable', true)) {
		started.push(await startServer(context, 'ruff', 'Ruff', 'ruff', cfg.get<string>('ruff.path', ''), ['server']));
	}
	if (cfg.get<string>('typeServer', 'ty') === 'basedpyright') {
		// basedpyright runs the workspace's interpreter, so never in a restricted workspace
		if (vscode.workspace.isTrusted) {
			started.push(await startServer(context, 'basedpyright', 'basedpyright', 'basedpyright-langserver', '', ['--stdio']));
		}
	} else {
		started.push(await startServer(context, 'ty', 'ty', 'ty', cfg.get<string>('ty.path', ''), ['server'], tyOptions(currentInterpreter(context))));
	}
	clients = started.filter((c): c is LanguageClient => !!c);
}

async function selectInterpreter(context: vscode.ExtensionContext): Promise<void> {
	// `uv python find` executes the interpreters it finds, so a repo's own `.venv` must not run before trust.
	if (!vscode.workspace.isTrusted) {
		vscode.window.showWarningMessage('Python: Select Interpreter is disabled in a restricted workspace.');
		return;
	}
	const found: vscode.QuickPickItem[] = [];
	for await (const i of findInterpreters(vscode.workspace.workspaceFolders?.[0]?.uri.fsPath)) {
		found.push({ label: i.label, description: i.path });
	}
	const picked = await vscode.window.showQuickPick(found, { placeHolder: 'Select a Python interpreter' });
	if (picked?.description) {
		await context.workspaceState.update(INTERPRETER_KEY, picked.description);
		await restart(context);
	}
}

// Serialize (re)starts so two overlapping calls never leave a second set of servers running.
let pending: Promise<void> = Promise.resolve();
const restart = (context: vscode.ExtensionContext) => pending = pending.then(() => startAll(context));

export function activate(context: vscode.ExtensionContext): void {
	const interpreter = () => currentInterpreter(context);
	context.subscriptions.push(
		vscode.commands.registerCommand('tenacity.python.selectInterpreter', () => selectInterpreter(context)),
		vscode.commands.registerCommand('tenacity.python.runFile', () => runFile(interpreter())),
		vscode.commands.registerCommand('tenacity.python.restartServers', () => restart(context)),
		vscode.workspace.onDidChangeConfiguration(e => e.affectsConfiguration('tenacity.python') && restart(context)),
		vscode.workspace.onDidGrantWorkspaceTrust(() => restart(context)),
	);
	registerDebug(context, interpreter);
	restart(context);
	// pytest runs the workspace's code, so never in a restricted workspace
	if (vscode.workspace.isTrusted) {
		registerTesting(context, interpreter);
	} else {
		const d = vscode.workspace.onDidGrantWorkspaceTrust(() => { d.dispose(); registerTesting(context, interpreter); });
		context.subscriptions.push(d);
	}
}

export function deactivate(): Promise<void> {
	return stopAll();
}
