/*---------------------------------------------------------------------------------------------
 *  Copyright (c) Microsoft Corporation. All rights reserved.
 *  Licensed under the MIT License. See License.txt in the project root for license information.
 *--------------------------------------------------------------------------------------------*/

import { ProxyChannel } from '../../../base/parts/ipc/common/ipc.js';
import { Server } from '../../../base/parts/ipc/node/ipc.mp.js';
import { localize } from '../../../nls.js';
import { OPTIONS, parseArgs } from '../../environment/node/argv.js';
import { NativeEnvironmentService } from '../../environment/node/environmentService.js';
import { getLogLevel, isDevConsoleLogForwardingEnabled, registerDevConsoleLogForwarder } from '../../log/common/log.js';
import { LogService } from '../../log/common/logService.js';
import { LoggerService } from '../../log/node/loggerService.js';
import product from '../../product/common/product.js';
import { IProductService } from '../../product/common/productService.js';
import { IReconnectConstants, TerminalIpcChannels } from '../common/terminal.js';
import { PtyService } from './ptyService.js';
import { DisposableStore } from '../../../base/common/lifecycle.js';
import { markNodeCompileCacheReady } from '../../../base/node/nodeCompileCache.js';
import { Emitter } from '../../../base/common/event.js';
import { IConfigurationService } from '../../configuration/common/configuration.js';
import { RequestStore } from '../common/requestStore.js';
import { IRequestResolveVariablesEvent } from '../common/terminal.js';
import { detectAvailableProfiles } from './terminalProfiles.js';

startPtyHost();

function startPtyHost() {
	// Parse environment variables
	const reconnectConstants: IReconnectConstants = {
		graceTime: parseInt(process.env.VSCODE_RECONNECT_GRACE_TIME || '0'),
		shortGraceTime: parseInt(process.env.VSCODE_RECONNECT_SHORT_GRACE_TIME || '0'),
		scrollback: parseInt(process.env.VSCODE_RECONNECT_SCROLLBACK || '100')
	};

	// Sanitize environment
	delete process.env.VSCODE_RECONNECT_GRACE_TIME;
	delete process.env.VSCODE_RECONNECT_SHORT_GRACE_TIME;
	delete process.env.VSCODE_RECONNECT_SCROLLBACK;

	// Setup RPC, over the port the Rust main process sends (src-tauri/src/services/pty_host.rs)
	const server = new Server();

	const disposables = new DisposableStore();

	// Services
	const productService: IProductService = { _serviceBrand: undefined, ...product };
	const environmentService = new NativeEnvironmentService(parseArgs(process.argv, OPTIONS), productService);
	const loggerService = new LoggerService(getLogLevel(environmentService), environmentService.logsHome);
	const logger = loggerService.createLogger('ptyhost', { name: localize('ptyHost', "Pty Host") });
	const logService = new LogService(logger);
	if (!environmentService.isBuilt && isDevConsoleLogForwardingEnabled) {
		disposables.add(registerDevConsoleLogForwarder(logService));
	}

	// Init pty service
	const ptyService = new PtyService(logService, productService, reconnectConstants, 0);
	// Profile detection lives in the pty host here, as there is no Electron main process wrapper (ptyHostService.ts).
	const onPtyHostRequestResolveVariables = disposables.add(new Emitter<IRequestResolveVariablesEvent>());
	const resolveVariablesRequestStore = disposables.add(new RequestStore<string[], { workspaceId: string; originalText: string[] }>(undefined, logService));
	disposables.add(resolveVariablesRequestStore.onCreateRequest(onPtyHostRequestResolveVariables.fire, onPtyHostRequestResolveVariables));
	// The renderer always passes profiles and defaultProfile (macOS), so a configuration service that returns undefined is enough.
	const configurationService = { getValue: () => undefined } as unknown as IConfigurationService;
	Object.assign(ptyService, {
		onPtyHostRequestResolveVariables: onPtyHostRequestResolveVariables.event,
		// shortcut: profile detection uses the pty host's process.env, not the resolved login-shell env; pass the shell env if detected shells are missing when launched from Finder
		getProfiles: (workspaceId: string, profiles: unknown, defaultProfile: unknown, includeDetectedProfiles: boolean = false) =>
			detectAvailableProfiles(profiles, defaultProfile, includeDetectedProfiles, configurationService, process.env, undefined, logService,
				text => resolveVariablesRequestStore.createRequest({ workspaceId, originalText: text })),
		acceptPtyHostResolvedVariables: async (requestId: number, resolved: string[]) => resolveVariablesRequestStore.acceptReply(requestId, resolved)
	});
	server.registerChannel(TerminalIpcChannels.PtyHost, ProxyChannel.fromService(ptyService, disposables));
	markNodeCompileCacheReady(message => logService.info(message));

	// Clean up
	process.once('exit', () => {
		logService.trace('Pty host exiting');
		logService.dispose();
		ptyService.dispose();
	});
}
