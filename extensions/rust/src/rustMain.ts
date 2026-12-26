/*---------------------------------------------------------------------------------------------
 *  Copyright (c) Microsoft Corporation. All rights reserved.
 *  Licensed under the MIT License. See License.txt in the project root for license information.
 *--------------------------------------------------------------------------------------------*/
import { execFile } from 'node:child_process';
import * as os from 'node:os';
import * as path from 'node:path';
import * as vscode from 'vscode';
import { LanguageClient } from 'vscode-languageclient/node';
import { findServer, isExecutable } from './serverLookup';

const dontShowKey = 'rust.dontShowServerMissing';
let client: LanguageClient | undefined;

function rustupWhich(): Promise<string | undefined | null> {
	// rustup is only asked if it is on PATH or in ~/.cargo/bin; any failure just means "not found here".
	const dirs = [...(process.env.PATH ?? '').split(path.delimiter), path.join(os.homedir(), '.cargo', 'bin')];
	const rustup = dirs.map(dir => dir && path.join(dir, 'rustup')).find(f => f && isExecutable(f));
	if (!rustup) {
		return Promise.resolve(null);
	}
	return new Promise(resolve => execFile(rustup, ['which', 'rust-analyzer'], { timeout: 5000 }, (err, stdout) => resolve(err ? undefined : stdout.trim() || undefined)));
}

// start/stop run one at a time, so a restart during a start can't leave two clients.
let queue: Promise<unknown> = Promise.resolve();
const serial = (f: () => Promise<void>): Promise<void> => (queue = queue.then(f, f)) as Promise<void>;

async function start(context: vscode.ExtensionContext): Promise<void> {
	// rust-analyzer runs cargo, build scripts and proc macros from the folder: only in trusted workspaces.
	if (client || !vscode.workspace.isTrusted) {
		return;
	}
	const config = vscode.workspace.getConfiguration('tenacity.rust');
	if (!config.get<boolean>('server.enable', true)) {
		return;
	}
	const command = await findServer(config.get<string>('server.path', ''), os.homedir(), process.env.PATH ?? '', rustupWhich);
	if (!command) {
		if (!context.globalState.get<boolean>(dontShowKey)) {
			const dontShow = vscode.l10n.t("Don't show again");
			// not awaited: a restart has to work while the message is still open
			vscode.window.showInformationMessage(vscode.l10n.t('rust-analyzer was not found. Install with `rustup component add rust-analyzer`.'), dontShow)
				.then(choice => choice === dontShow ? context.globalState.update(dontShowKey, true) : undefined);
		}
		return;
	}
	client = new LanguageClient('rust', 'Rust Language Server', {
		command,
		args: config.get<string[]>('server.args', []),
		options: { cwd: vscode.workspace.workspaceFolders?.[0]?.uri.fsPath },
	}, {
		documentSelector: [{ scheme: 'file', language: 'rust' }],
	});
	// A server that fails to start must not fail the extension's activation.
	await client.start().catch(e => client?.outputChannel.appendLine(`Failed to start: ${e instanceof Error ? e.message : e}`));
}

async function stop(): Promise<void> {
	const c = client;
	client = undefined;
	await c?.stop().catch(() => undefined); // stopping a client that failed to start rejects
}

export async function activate(context: vscode.ExtensionContext): Promise<void> {
	context.subscriptions.push(
		vscode.commands.registerCommand('rust.restartServer', () => serial(async () => { await stop(); await start(context); })),
		vscode.workspace.onDidGrantWorkspaceTrust(() => serial(() => start(context))),
	);
	await serial(() => start(context));
}

export function deactivate(): Promise<void> {
	return serial(stop);
}
