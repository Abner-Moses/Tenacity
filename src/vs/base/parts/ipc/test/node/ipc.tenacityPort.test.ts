/*---------------------------------------------------------------------------------------------
 *  Copyright (c) Continuum. Licensed under the MIT License.
 *--------------------------------------------------------------------------------------------*/

import assert from 'assert';
import { createServer, Server, Socket } from 'net';
import { mkdtempSync, rmSync } from 'fs';
import { tmpdir } from 'os';
import { join } from 'path';
import { ParentPort, TenacityMessagePort } from '../../node/ipc.tenacityPort.js';

function frame(payload: Buffer): Buffer {
	const header = Buffer.alloc(4);
	header.writeUInt32BE(payload.length, 0);
	return Buffer.concat([header, payload]);
}

suite('Tenacity MessagePort shim', () => {

	let dir: string;
	let n = 0;
	const servers: Server[] = [];
	const opened: TenacityMessagePort[] = [];

	setup(() => { dir = mkdtempSync(join(tmpdir(), 'tnp-')); });
	teardown(() => {
		opened.splice(0).forEach(p => p.close());
		servers.splice(0).forEach(s => s.close());
		rmSync(dir, { recursive: true, force: true });
	});

	/** Binds a socket the way the Rust side does; resolves with the path and the accepted socket. */
	function bind(): Promise<{ path: string; peer: Promise<Socket> }> {
		const path = join(dir, `s${n++}`);
		const server = createServer();
		servers.push(server);
		const peer = new Promise<Socket>(resolve => server.once('connection', resolve));
		return new Promise(resolve => server.listen(path, () => resolve({ path, peer })));
	}

	function plain(path: string): TenacityMessagePort {
		const port = new TenacityMessagePort(path, b => ({ data: Buffer.from(b), ports: [] }), false);
		opened.push(port);
		return port;
	}

	function collect(port: TenacityMessagePort, count: number): Promise<unknown[]> {
		const got: unknown[] = [];
		return new Promise(resolve => port.on('message', (e: { data: unknown }) => {
			got.push(e.data);
			if (got.length === count) {
				resolve(got);
			}
		}));
	}

	test('frames split across chunks, a zero-length frame and two frames in one chunk', async () => {
		const { path, peer } = await bind();
		const port = plain(path);
		const result = collect(port, 4);
		port.start();
		const sock = await peer;
		const all = Buffer.concat([frame(Buffer.from('hello')), frame(Buffer.alloc(0)), frame(Buffer.from('a')), frame(Buffer.from('b'))]);
		sock.write(all.subarray(0, 2));
		await new Promise(r => setTimeout(r, 10));
		sock.write(all.subarray(2, 7));
		await new Promise(r => setTimeout(r, 10));
		sock.write(all.subarray(7));
		const got = await result as Buffer[];
		assert.deepStrictEqual(got.map(b => b.toString()), ['hello', '', 'a', 'b']);
	});

	test('postMessage writes a length-prefixed frame', async () => {
		const { path, peer } = await bind();
		const port = plain(path);
		port.postMessage(Buffer.from('xyz'));
		const sock = await peer;
		const data = await new Promise<Buffer>(resolve => sock.once('data', resolve));
		assert.deepStrictEqual(data, frame(Buffer.from('xyz')));
	});

	test('messages wait for start()', async () => {
		const { path, peer } = await bind();
		const port = plain(path);
		let seen = 0;
		port.on('message', () => seen++);
		(await peer).write(frame(Buffer.from('a')));
		await new Promise(r => setTimeout(r, 30));
		assert.strictEqual(seen, 0);
		port.start();
		assert.strictEqual(seen, 1);
	});

	test('parentPort keeps a message that arrives before any listener', async () => {
		const { path, peer } = await bind();
		const pp = new ParentPort(path);
		opened.push(pp);
		(await peer).write(frame(Buffer.from(JSON.stringify({ data: 'early' }))));
		await new Promise(r => setTimeout(r, 30));
		const e = await new Promise<{ data: unknown }>(resolve => pp.once('message', resolve));
		assert.strictEqual(e.data, 'early');
	});

	test('a once listener takes one message, the next waits for the next listener', async () => {
		const { path, peer } = await bind();
		const pp = new ParentPort(path);
		opened.push(pp);
		(await peer).write(Buffer.concat([frame(Buffer.from('{"data":1}')), frame(Buffer.from('{"data":2}'))]));
		const first = await new Promise<{ data: unknown }>(resolve => pp.once('message', resolve));
		assert.strictEqual(first.data, 1);
		await new Promise(r => setTimeout(r, 30));
		const second = await new Promise<{ data: unknown }>(resolve => pp.once('message', resolve));
		assert.strictEqual(second.data, 2);
	});

	test('a 5 MB message in 64 KB chunks arrives intact', async () => {
		const { path, peer } = await bind();
		const port = plain(path);
		const result = collect(port, 1);
		port.start();
		const big = Buffer.alloc(5 * 1024 * 1024, 7);
		big.writeUInt32BE(0xdeadbeef, big.length - 4);
		const all = frame(big);
		const sock = await peer;
		for (let i = 0; i < all.length; i += 65536) {
			sock.write(all.subarray(i, i + 65536));
		}
		const got = (await result)[0] as Buffer;
		assert.ok(got.equals(big));
	});

	test('close from the server emits close', async () => {
		const { path, peer } = await bind();
		const port = plain(path);
		const closed = new Promise<void>(resolve => port.on('close', resolve));
		(await peer).destroy();
		await closed;
	});

	test('parentPort message with a transferred port path delivers a working port', async () => {
		const parent = await bind();
		const child = await bind();
		const pp = new ParentPort(parent.path);
		opened.push(pp);
		const event = new Promise<{ data: unknown; ports: TenacityMessagePort[] }>(resolve => pp.once('message', resolve));
		(await parent.peer).write(frame(Buffer.from(JSON.stringify({ data: { n: 1 }, ports: [child.path] }))));
		const e = await event;
		assert.deepStrictEqual(e.data, { n: 1 });
		assert.strictEqual(e.ports.length, 1);

		const port = e.ports[0];
		opened.push(port);
		const result = collect(port, 1);
		port.start();
		(await child.peer).write(frame(Buffer.from('ping')));
		assert.strictEqual(((await result)[0] as Buffer).toString(), 'ping');

		// and parentPort sends the JSON envelope back
		pp.postMessage('ready');
		const out = await new Promise<Buffer>(resolve => parentPeerData(parent.peer, resolve));
		assert.deepStrictEqual(JSON.parse(out.subarray(4).toString()), { data: 'ready' });
	});
});

function parentPeerData(peer: Promise<Socket>, cb: (b: Buffer) => void): void {
	peer.then(s => s.once('data', cb));
}
