/*---------------------------------------------------------------------------------------------
 *  Copyright (c) Microsoft Corporation. All rights reserved.
 *  Licensed under the MIT License. See License.txt in the project root for license information.
 *--------------------------------------------------------------------------------------------*/
import * as path from 'path';
import * as vscode from 'vscode';
import { discoverInterpreters, shellQuote, venvEnv } from './tools';

export async function runFile(interpreterSetting: string): Promise<void> {
	const editor = vscode.window.activeTextEditor;
	if (!editor || editor.document.languageId !== 'python' || editor.document.uri.scheme !== 'file') {
		return;
	}
	if (!vscode.workspace.isTrusted) {
		vscode.window.showWarningMessage('Python: Run Python File is disabled in a restricted workspace.');
		return;
	}
	if (editor.document.isDirty && !await editor.document.save()) {
		return;
	}
	const file = editor.document.uri.fsPath;
	const folder = vscode.workspace.getWorkspaceFolder(editor.document.uri)?.uri.fsPath ?? path.dirname(file);
	const interpreter = interpreterSetting || (await discoverInterpreters(folder))[0]?.path || 'python3';
	// A reused terminal keeps the env it was created with.
	const terminal = vscode.window.terminals.find(t => t.name === 'Python' && t.exitStatus === undefined)
		?? vscode.window.createTerminal({ name: 'Python', cwd: folder, env: venvEnv(interpreter, process.env.PATH) });
	terminal.show();
	terminal.sendText(`${shellQuote(interpreter)} ${shellQuote(file)}`);
}
