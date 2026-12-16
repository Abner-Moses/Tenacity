/*---------------------------------------------------------------------------------------------
 *  Copyright (c) Microsoft Corporation. All rights reserved.
 *  Licensed under the MIT License. See License.txt in the project root for license information.
 *--------------------------------------------------------------------------------------------*/
import { execFile } from 'node:child_process';
import { promisify } from 'node:util';
import { commands, ExtensionContext, window, workspace } from 'vscode';
import { LanguageClient, TransportKind } from 'vscode-languageclient/node';
import { findServer } from './server';

const HINT_KEY = 'tenacity.clangd.hideInstallHint';
let client: LanguageClient | undefined;

export async function activate(context: ExtensionContext): Promise<void> {
	const config = workspace.getConfiguration('tenacity.clangd');
	if (!config.get<boolean>('server.enable', true)) {
		return;
	}

	// shortcut: macOS only, Apple's command-line tools ship clangd; ask xcrun where it is
	const known = ['/opt/homebrew/opt/llvm/bin/clangd'];
	try {
		const { stdout } = await promisify(execFile)('/usr/bin/xcrun', ['--find', 'clangd']);
		known.unshift(stdout.trim());
	} catch {
		// no command-line tools: fall through to Homebrew and PATH
	}

	const command = findServer(config.get<string>('server.path', ''), known, process.env.PATH);
	if (!command) {
		if (!context.globalState.get<boolean>(HINT_KEY)) {
			const dontShow = "Don't show again";
			const pick = await window.showInformationMessage('clangd was not found. Install Xcode command-line tools (`xcode-select --install`) or `brew install llvm`.', dontShow);
			if (pick === dontShow) {
				await context.globalState.update(HINT_KEY, true);
			}
		}
		return;
	}

	client = new LanguageClient('clangd', 'clangd', {
		command,
		args: config.get<string[]>('server.args', []),
		transport: TransportKind.stdio,
		options: { cwd: workspace.workspaceFolders?.[0]?.uri.fsPath },
	}, {
		documentSelector: ['c', 'cpp', 'objective-c', 'objective-cpp'].map(language => ({ scheme: 'file', language })),
	});
	context.subscriptions.push(commands.registerCommand('tenacity.clangd.restart', () => client?.restart()));
	await client.start();
}

export async function deactivate(): Promise<void> {
	await client?.stop();
}
