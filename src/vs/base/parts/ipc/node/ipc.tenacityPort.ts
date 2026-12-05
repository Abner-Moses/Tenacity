/*---------------------------------------------------------------------------------------------
 *  Copyright (c) Continuum. Licensed under the MIT License.
 *--------------------------------------------------------------------------------------------*/

// Node side of the Tenacity MessagePort broker (src-tauri/src/services/message_port.rs, ROADMAP 4.3).
// Plain Node has no Electron utility-process ports, so this gives `process.parentPort` and
// MessagePortMain-like ports on top of Unix sockets. The Rust side binds, we connect.
//
// Wire format (every port): each message is a 4-byte big-endian length, then the payload bytes.
// - A plain port: the payload is the raw bytes of one `postMessage(buffer)`; the 'message' event
//   delivers `{ data: Buffer, ports: [] }`.
// - The parent port: the payload is UTF-8 JSON `{ "data": <any JSON>, "ports": [<socket path>...] }`.
//   Each path in `ports` is the socket of a transferred port; the event gets a port for each.
// - The parent port's socket path comes from env VSCODE_TENACITY_PARENT_PORT.
//
// shortcut: parentPort carries JSON only (no binary payloads) and its postMessage can't transfer
// ports (nothing sends one to the parent); upgrade if a sender needs it.

import { EventEmitter } from 'events';
import { connect, Socket } from 'net';

export const PARENT_PORT_ENV = 'VSCODE_TENACITY_PARENT_PORT';

export interface ITenacityMessageEvent {
	data: unknown;
	ports: TenacityMessagePort[];
}

export class TenacityMessagePort extends EventEmitter {

	private readonly socket: Socket;
	private pending: Buffer = Buffer.alloc(0);
	private started: boolean;
	private readonly queue: Buffer[] = [];

	/** @param autoStart parentPort delivers right away; plain ports wait for `start()` like MessagePortMain */
	constructor(path: string, private readonly decode: (payload: Buffer) => ITenacityMessageEvent, autoStart: boolean) {
		super();
		this.started = autoStart;
		this.socket = connect(path);
		this.socket.on('data', chunk => this.onData(chunk));
		this.socket.on('error', () => { /* 'close' follows */ });
		this.socket.on('close', () => this.emit('close'));
	}

	private onData(chunk: Buffer): void {
		this.pending = this.pending.length ? Buffer.concat([this.pending, chunk]) : chunk;
		while (this.pending.length >= 4) {
			const end = 4 + this.pending.readUInt32BE(0);
			if (this.pending.length < end) {
				return;
			}
			const payload = this.pending.subarray(4, end);
			this.pending = this.pending.subarray(end);
			if (this.started) {
				this.emit('message', this.decode(payload));
			} else {
				this.queue.push(payload);
			}
		}
	}

	start(): void {
		this.started = true;
		for (const payload of this.queue.splice(0)) {
			this.emit('message', this.decode(payload));
		}
	}

	protected send(payload: Uint8Array): void {
		const header = Buffer.alloc(4);
		header.writeUInt32BE(payload.byteLength, 0);
		this.socket.write(header);
		this.socket.write(payload);
	}

	postMessage(message: unknown): void {
		this.send(message as Uint8Array);
	}

	close(): void {
		this.socket.destroy();
	}
}

/** `process.parentPort`: a JSON envelope in both directions. */
export class ParentPort extends TenacityMessagePort {

	constructor(path: string) {
		super(path, payload => {
			const { data, ports } = JSON.parse(payload.toString('utf8')) as { data: unknown; ports?: string[] };
			return { data, ports: (ports ?? []).map(p => new TenacityMessagePort(p, buf => ({ data: Buffer.from(buf), ports: [] }), false)) };
		}, true);
	}

	override postMessage(message: unknown): void {
		this.send(Buffer.from(JSON.stringify({ data: message })));
	}
}

/** Defines `process.parentPort` when the parent gave us a socket path for it. Returns whether it did. */
export function installTenacityParentPort(): boolean {
	const path = process.env[PARENT_PORT_ENV];
	if (!path || (process as { parentPort?: unknown }).parentPort) {
		return false;
	}
	(process as unknown as { parentPort: ParentPort }).parentPort = new ParentPort(path);
	return true;
}
