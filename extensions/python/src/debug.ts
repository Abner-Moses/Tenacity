/*---------------------------------------------------------------------------------------------
 *  Copyright (c) Microsoft Corporation. All rights reserved.
 *  Licensed under the MIT License. See License.txt in the project root for license information.
 *--------------------------------------------------------------------------------------------*/
import * as vscode from 'vscode';
import * as path from 'path';
import { execFile } from 'child_process';
import * as fs from 'fs';
import { fillConfig, findBinary, resolveInterpreter } from './tools';

function hasDebugpy(python: string): Promise<boolean> {
	return new Promise(resolve => execFile(python, ['-c', 'import debugpy'], { timeout: 10000 }, err => resolve(!err)));
}

async function offerInstall(python: string): Promise<void> {
	const uv = findBinary('uv', '', undefined, process.env.PATH);
	const choices = [...(uv ? ['Install with uv'] : []), 'Install with pip'];
	const choice = await vscode.window.showErrorMessage(`Python: debugpy is not installed for ${python}.`, ...choices);
	if (!choice) {
		return;
	}
	const [shellPath, shellArgs] = choice === 'Install with uv' && uv
		? [uv, ['pip', 'install', '--python', python, 'debugpy']]
		: [python, ['-m', 'pip', 'install', 'debugpy']];
	vscode.window.createTerminal({ name: 'Install debugpy', shellPath, shellArgs }).show();
}

export function registerDebug(context: vscode.ExtensionContext, selectedInterpreter: () => string): void {
	context.subscriptions.push(
		vscode.debug.registerDebugConfigurationProvider('python', {
			async resolveDebugConfiguration(folder, config) {
				if (!vscode.workspace.isTrusted) {
					vscode.window.showErrorMessage('Python: debugging runs workspace code and is disabled in a restricted workspace.');
					return undefined;
				}
				const filled = fillConfig(config, vscode.window.activeTextEditor?.document.languageId, await resolveInterpreter(selectedInterpreter(), folder?.uri.fsPath));
				if (!filled) {
					vscode.window.showErrorMessage('Python: open a Python file to debug, or add a launch configuration.');
					return undefined;
				}
				if (path.isAbsolute(filled.python) && !fs.existsSync(filled.python)) {
					vscode.window.showErrorMessage(`Python interpreter not found: ${filled.python}`);
					return undefined;
				}
				if (!await hasDebugpy(filled.python)) {
					offerInstall(filled.python); // not awaited: VS Code ignores further debug starts until this returns
					return undefined;
				}
				return filled;
			}
		}),
		vscode.debug.registerDebugAdapterDescriptorFactory('python', {
			createDebugAdapterDescriptor(session) {
				return new vscode.DebugAdapterExecutable(session.configuration.python, ['-m', 'debugpy.adapter']);
			}
		}),
	);
}
