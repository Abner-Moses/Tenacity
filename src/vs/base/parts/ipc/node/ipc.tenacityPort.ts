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
// - The parent port's socket path comes from env VSCODE_TENACITY_PARENT_PORT (removed from env once read).
// - Messages are queued until a 'message' listener exists (and, for plain ports, `start()` was called);
//   delivery checks the listener count before each message, so a `once` listener gets exactly one.
// - When the parent port closes, installTenacityParentPort exits the process (like a utility process).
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
	private chunks: Buffer[] = [];
	private total = 0;
	private started: boolean;
	private readonly queue: Buffer[] = [];
	/** The last socket error, so the owner can report it when the port closes. */
	lastError: Error | undefined;

	/** @param autoStart parentPort starts right away; plain ports wait for `start()` like MessagePortMain. Either way nothing is delivered while no 'message' listener exists (Electron's parentPort starts on the first listener). */
	constructor(path: string, private readonly decode: (payload: Buffer) => ITenacityMessageEvent, autoStart: boolean) {
		super();
		this.started = autoStart;
		this.socket = connect(path);
		this.socket.on('data', chunk => this.onData(chunk));
		this.socket.on('error', err => { this.lastError = err; /* 'close' follows */ });
		this.socket.on('close', () => this.emit('close'));
		// 'newListener' fires before the listener is added, so flush on the next tick.
		this.on('newListener', name => name === 'message' && process.nextTick(() => this.flush()));
	}

	private onData(chunk: Buffer): void {
		this.chunks.push(chunk);
		this.total += chunk.length;
		// Concatenate only once a whole message is here, so a big message costs one copy.
		while (this.total >= 4) {
			const head = this.chunks[0].length >= 4 ? this.chunks[0] : this.concat();
			const end = 4 + head.readUInt32BE(0);
			if (this.total < end) {
				break;
			}
			const all = this.concat();
			this.queue.push(all.subarray(4, end));
			this.chunks = end < all.length ? [all.subarray(end)] : [];
			this.total -= end;
		}
		this.flush();
	}

	/** Joins the received chunks into one buffer (kept as the only chunk). */
	private concat(): Buffer {
		if (this.chunks.length > 1) {
			this.chunks = [Buffer.concat(this.chunks, this.total)];
		}
		return this.chunks[0];
	}

	private flush(): void {
		// check before EACH emit: a `once` listener takes exactly one message
		while (this.started && this.queue.length && this.listenerCount('message') > 0) {
			this.emit('message', this.decode(this.queue.shift()!));
		}
	}

	start(): void {
		this.started = true;
		this.flush();
	}

	protected send(payload: Uint8Array): void {
		const header = Buffer.alloc(4);
		header.writeUInt32BE(payload.byteLength, 0);
		this.socket.cork();
		this.socket.write(header);
		this.socket.write(payload);
		this.socket.uncork();
	}

	postMessage(message: unknown): void {
		this.send(message as Uint8Array);
	}

	close(): void {
		this.socket.end();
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
	delete process.env[PARENT_PORT_ENV]; // grandchildren must not think they are utility processes
	if (!path || (process as { parentPort?: unknown }).parentPort) {
		return false;
	}
	const port = new ParentPort(path);
	// Electron's utility process dies with its parent link
	port.on('close', () => {
		if (port.lastError) {
			console.error(`parentPort closed: ${port.lastError.message}`);
		}
		process.exit(port.lastError ? 1 : 0);
	});
	(process as unknown as { parentPort: ParentPort }).parentPort = port;
	return true;
}
