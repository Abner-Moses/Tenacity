/*---------------------------------------------------------------------------------------------
 *  Tenacity: the workbench's `window.vscode`, on Tauri instead of Electron.
 *
 *  Same API as upstream src/vs/base/parts/sandbox/electron-browser/preload.ts (the contract is
 *  src/vs/base/parts/sandbox/electron-browser/globals.ts). Injected by src-tauri/src/lib.rs as
 *  an initialization script; `__TENACITY_BOOT__` is replaced with static process info.
 *--------------------------------------------------------------------------------------------*/
(function () {
	'use strict';

	const boot = __TENACITY_BOOT__;
	const { invoke, Channel } = window.__TAURI__.core;

	// WebKit paints an unstyled page white until the workbench draws.
	document.documentElement.style.backgroundColor = boot.background;

	// Debug builds: copy renderer errors to the terminal (`[renderer]` lines on stderr), because the
	// WKWebView console is only visible in Safari's Web Inspector (docs/WORKAROUNDS.md W28).
	if (boot.dev) {
		const text = x => x instanceof Error ? (x.stack || String(x)) : typeof x === 'string' ? x : (() => { try { return JSON.stringify(x); } catch { return String(x); } })();
		for (const level of ['error', 'warn']) {
			const original = console[level].bind(console);
			console[level] = (...args) => {
				original(...args);
				invoke('vscode_send', { channel: 'vscode:rendererLog', args: [level, ...args.map(text)] }).catch(() => { });
			};
		}
		window.addEventListener('error', e => console.error('[uncaught]', e.message, `${e.filename}:${e.lineno}`, e.error));
		window.addEventListener('unhandledrejection', e => console.error('[unhandled rejection]', e.reason));
	}

	function validateIPC(channel) {
		if (!channel?.startsWith('vscode:')) {
			throw new Error(`Unsupported event IPC channel '${channel}'`);
		}
		return true;
	}

	// ---- ipcRenderer ------------------------------------------------------------------------

	const listeners = new Map(); // channel -> Set<listener>

	function emit(channel, args) {
		for (const listener of [...(listeners.get(channel) ?? [])]) {
			listener({ sender: undefined, ports: [] }, ...args);
		}
	}

	// Main -> renderer. Raw bytes are `vscode:message` RPC frames; JSON is a named event.
	const fromMain = new Channel();
	fromMain.onmessage = message => {
		if (message instanceof ArrayBuffer) {
			emit('vscode:message', [new Uint8Array(message)]);
		} else {
			emit(message.channel, message.args ?? []);
		}
	};

	// shortcut: one send at a time keeps RPC frames ordered (Tauri invokes may overtake each
	// other); batch frames if IPC latency shows up in profiles.
	let sendQueue = Promise.resolve();
	function send(channel, args) {
		const run = () => {
			switch (channel) {
				case 'vscode:hello': return invoke('vscode_hello', { onMessage: fromMain });
				case 'vscode:message': return invoke('vscode_message', args[0]);
				default: return invoke('vscode_send', { channel, args });
			}
		};
		sendQueue = sendQueue.then(run).catch(error => console.error(`[tenacity] ${channel}:`, error));
	}

	const ipcRenderer = {
		send(channel, ...args) {
			if (validateIPC(channel)) {
				send(channel, args);
			}
		},
		invoke(channel, ...args) {
			validateIPC(channel);
			return invoke('vscode_invoke', { channel, args });
		},
		on(channel, listener) {
			validateIPC(channel);
			if (!listeners.has(channel)) {
				listeners.set(channel, new Set());
			}
			listeners.get(channel).add(listener);
			return this;
		},
		once(channel, listener) {
			const wrapper = (...args) => {
				this.removeListener(channel, wrapper);
				listener(...args);
			};
			return this.on(channel, wrapper);
		},
		removeListener(channel, listener) {
			validateIPC(channel);
			listeners.get(channel)?.delete(listener);
			return this;
		}
	};

	// ---- window configuration ---------------------------------------------------------------

	let configuration = undefined;
	const resolveConfiguration = (async () => {
		try {
			configuration = await ipcRenderer.invoke('vscode:windowConfig');
			Object.assign(boot.env, configuration.userEnv);
			globals.webFrame.setZoomLevel(configuration.zoomLevel ?? 0);
			return configuration;
		} catch (error) {
			throw new Error(`Preload: unable to fetch vscode-window-config: ${error}`);
		}
	})();

	const resolveShellEnv = (async () => {
		const [userEnv, shellEnv] = await Promise.all([
			resolveConfiguration.then(c => c.userEnv),
			ipcRenderer.invoke('vscode:fetchShellEnv')
		]);
		return { ...boot.env, ...shellEnv, ...userEnv };
	})();

	// ---- globals ----------------------------------------------------------------------------

	// WebKit's own right-click menu ("Reload") would open on top of ours; Electron has none (W79).
	// Bubble phase on purpose: the workbench skips its text-input menu when the event is already prevented.
	window.addEventListener('contextmenu', e => e.preventDefault());

	const globals = {
		ipcRenderer,
		ipcMessagePort: {
			acquire(responseChannel, nonce) {
				validateIPC(responseChannel);
				// The renderer end is a DOM MessagePort; Rust (message_port.rs) bridges its bytes to a Unix socket.
				const { port1, port2 } = new MessageChannel();
				const fromPeer = new Channel();
				fromPeer.onmessage = frame => {
					// An empty frame means the Rust side closed: stop sending to a closed port.
					if (frame.byteLength === 0) {
						port2.close();
						return;
					}
					port2.postMessage(new Uint8Array(frame));
				};
				invoke('vscode_port_open', { nonce, onMessage: fromPeer }).catch(error => console.error('[tenacity] port open:', error));
				// shortcut: one send at a time (like `send`) keeps messages ordered.
				let queue = Promise.resolve();
				port2.onmessage = e => {
					const bytes = e.data instanceof Uint8Array ? e.data : new Uint8Array(e.data);
					queue = queue.then(() => invoke('vscode_port_send', bytes, { headers: { nonce } })).catch(error => console.error('[tenacity] port send:', error));
				};
				window.postMessage(nonce, '*', [port1]);
			}
		},
		webFrame: {
			setZoomLevel(level) {
				if (typeof level === 'number') {
					// Electron zoom levels are steps of 20%.
					window.__TAURI__.webview.getCurrentWebview().setZoom(Math.pow(1.2, level)).catch(console.error);
				}
			}
		},
		webUtils: {
			getPathForFile(_file) {
				// WebKit doesn't expose paths; dropped paths will come from Tauri's drag-drop event.
				return '';
			}
		},
		process: {
			get platform() { return boot.platform; },
			get arch() { return boot.arch; },
			get env() { return { ...boot.env }; },
			get versions() { return boot.versions; },
			get type() { return 'renderer'; },
			get execPath() { return boot.execPath; },
			cwd() {
				return boot.env['VSCODE_CWD'] || boot.appRoot;
			},
			shellEnv() {
				return resolveShellEnv;
			},
			getProcessMemoryInfo() {
				return Promise.resolve({ private: 0, residentSet: 0, shared: 0 });
			},
			on(_type, _callback) { /* Electron process events have no equivalent here. */ }
		},
		context: {
			configuration() {
				return configuration;
			},
			resolveConfiguration() {
				return resolveConfiguration;
			}
		}
	};

	Object.defineProperty(window, 'vscode', { value: Object.freeze(globals), writable: false, configurable: false });
}());
