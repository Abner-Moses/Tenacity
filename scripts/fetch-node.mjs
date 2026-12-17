// Downloads the Node version in .nvmrc into <repo>/.build/node/ (bin/node + LICENSE), verified against
// that release's SHASUMS256.txt (fails closed). Usage: node scripts/fetch-node.mjs
// shortcut: macOS only, host arch; build both and lipo a universal binary when CI builds both.
import { execFile } from 'node:child_process';
import { createHash } from 'node:crypto';
import { mkdir, mkdtemp, readFile, rename, rm, writeFile } from 'node:fs/promises';
import { dirname, join } from 'node:path';
import { fileURLToPath } from 'node:url';
import { promisify } from 'node:util';

// Pinned next to .nvmrc: bump both together (hashes from https://nodejs.org/dist/v<version>/SHASUMS256.txt).
const pinned = {
	'24.22.3': {
		arm64: 'ff6e17d4874b76d272212b908cc020d6e815fba5a6c7eaaa06add725840307fd',
		x64: '977614af0504c81045e7fd85596dbca0e5f951b96681516dadafedcca8c447f7',
	},
};
const run = promisify(execFile);
const root = join(dirname(fileURLToPath(import.meta.url)), '..');
const version = (await readFile(join(root, '.nvmrc'), 'utf8')).trim().replace(/^v/, '');
const arch = process.arch === 'arm64' ? 'arm64' : 'x64';
const name = `node-v${version}-darwin-${arch}`;
const base = `https://nodejs.org/dist/v${version}`;
const outDir = join(root, '.build/node');

if ((await readFile(join(outDir, '.version'), 'utf8').catch(() => '')) === name) {
	console.log(`node ${version} (${arch}): up to date`);
	process.exit(0);
}
const get = async url => {
	const res = await fetch(url);
	if (!res.ok) {
		console.error(`download failed: ${url}: HTTP ${res.status}`);
		process.exit(1);
	}
	return Buffer.from(await res.arrayBuffer());
};
console.log(`node ${version} (${arch}): downloading`);
const sums = (await get(`${base}/SHASUMS256.txt`)).toString('utf8');
const expected = sums.split('\n').map(l => l.trim().split(/\s+/)).find(([, f]) => f === `${name}.tar.gz`)?.[0];
const bytes = await get(`${base}/${name}.tar.gz`);
const actual = createHash('sha256').update(bytes).digest('hex');
if (!expected || actual !== expected || actual !== pinned[version]?.[arch]) {
	console.error(`sha256 mismatch for ${name}.tar.gz: expected ${pinned[version]?.[arch] ?? '(no pin for this version: update scripts/fetch-node.mjs)'}, SHASUMS ${expected}, got ${actual}`);
	process.exit(1);
}
await rm(outDir, { recursive: true, force: true });
await mkdir(join(outDir, '..'), { recursive: true });
const tmp = await mkdtemp(join(root, '.build/.tmp-node-'));
try {
	await writeFile(join(tmp, 'a.tar.gz'), bytes);
	await run('tar', ['-xzf', join(tmp, 'a.tar.gz'), '-C', tmp, '--strip-components=1', '--', `${name}/bin/node`, `${name}/LICENSE`]);
	await rename(tmp, outDir);
	await writeFile(join(outDir, '.version'), name);
	await rm(join(outDir, 'a.tar.gz'));
} catch (e) {
	await rm(tmp, { recursive: true, force: true });
	throw e;
}
