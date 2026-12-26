/*---------------------------------------------------------------------------------------------
 *  Copyright (c) Microsoft Corporation. All rights reserved.
 *  Licensed under the MIT License. See License.txt in the project root for license information.
 *--------------------------------------------------------------------------------------------*/
import { execFile } from 'node:child_process';
import { promisify } from 'node:util';
import { commands, ExtensionContext, window, workspace } from 'vscode';
import { LanguageClient } from 'vscode-languageclient/node';
import { findServer } from './server';

const HINT_KEY = 'tenacity.clangd.hideInstallHint';
const run = promisify(execFile);
let client: LanguageClient | undefined;

// start/stop run one at a time, so a restart during a start can't leave two clients.
let queue: Promise<unknown> = Promise.resolve();
const serial = (f: () => Promise<void>): Promise<void> => (queue = queue.then(f, f)) as Promise<void>;

async function start(context: ExtensionContext): Promise<void> {
	if (client || !workspace.isTrusted) {
		return;
	}
	const config = workspace.getConfiguration('tenacity.clangd');
	if (!config.get<boolean>('server.enable', true)) {
		return;
	}

	const known = ['/opt/homebrew/opt/llvm/bin/clangd'];
	try {
		// shortcut: macOS only. Apple's command-line tools ship clangd. xcode-select -p never prompts;
		// xcrun --find would open the install dialog on every activation when the tools are missing.
		await run('/usr/bin/xcode-select', ['-p'], { timeout: 5000 });
		const { stdout } = await run('/usr/bin/xcrun', ['--find', 'clangd'], { timeout: 5000 });
		known.unshift(stdout.trim());
	} catch {
		// no command-line tools: fall through to Homebrew and PATH
	}

	const command = findServer(config.get<string>('server.path', ''), known, process.env.PATH);
	if (!command) {
		if (!context.globalState.get<boolean>(HINT_KEY)) {
			const dontShow = "Don't show again";
			// not awaited: a restart has to work while the message is still open
			window.showInformationMessage('clangd was not found. Install Xcode command-line tools (`xcode-select --install`) or `brew install llvm`.', dontShow)
				.then(pick => pick && context.globalState.update(HINT_KEY, true));
		}
		return;
	}

	client = new LanguageClient('clangd', 'clangd', {
		command,
		args: config.get<string[]>('server.args', []),
		options: { cwd: workspace.workspaceFolders?.[0]?.uri.fsPath },
	}, {
		documentSelector: ['c', 'cpp', 'objective-c', 'objective-cpp'].map(language => ({ scheme: 'file', language })),
	});
	// A server that fails to start must not fail the extension's activation.
	await client.start().catch(e => client?.outputChannel.appendLine(`Failed to start: ${e instanceof Error ? e.message : e}`));
}

async function stop(): Promise<void> {
	const c = client;
	client = undefined;
	await c?.stop().catch(() => undefined); // stopping a client that failed to start rejects
}

export async function activate(context: ExtensionContext): Promise<void> {
	context.subscriptions.push(
		commands.registerCommand('cpp.restartServer', () => serial(async () => { await stop(); await start(context); })),
		workspace.onDidGrantWorkspaceTrust(() => serial(() => start(context))),
	);
	await serial(() => start(context));
}

export function deactivate(): Promise<void> {
	return serial(stop);
}
