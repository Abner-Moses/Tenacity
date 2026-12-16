// Downloads the pinned Ruff and ty binaries (scripts/python-tools.json) into <repo>/.build/tools.
// Usage: node scripts/fetch-python-tools.mjs [--all]   (--all: both macOS architectures, into .build/tools/<target>/)
// shortcut: macOS only (decision 2026-12-01).
import { execFile } from 'node:child_process';
import { createHash } from 'node:crypto';
import { chmod, mkdir, mkdtemp, readFile, rename, rm, writeFile } from 'node:fs/promises';
import { tmpdir } from 'node:os';
import { dirname, join } from 'node:path';
import { fileURLToPath } from 'node:url';
import { promisify } from 'node:util';

const run = promisify(execFile);
const root = join(dirname(fileURLToPath(import.meta.url)), '..');
const pins = JSON.parse(await readFile(join(root, 'scripts/python-tools.json'), 'utf8'));
const hostTarget = process.arch === 'arm64' ? 'aarch64-apple-darwin' : 'x86_64-apple-darwin';
const targets = process.argv.includes('--all') ? ['aarch64-apple-darwin', 'x86_64-apple-darwin'] : [hostTarget];

for (const target of targets) {
	const outDir = process.argv.includes('--all') ? join(root, '.build/tools', target) : join(root, '.build/tools');
	await mkdir(outDir, { recursive: true });
	for (const [name, { version, targets: assets }] of Object.entries(pins)) {
		const asset = assets[target];
		const stamp = join(outDir, `.${name}-version`);
		const have = await readFile(stamp, 'utf8').catch(() => '');
		const exists = await readFile(join(outDir, name)).then(() => true, () => false);
		if (exists && have === `${version}\n${asset.sha256}`) {
			console.log(`${name} ${version} (${target}): up to date`);
			continue;
		}
		console.log(`${name} ${version} (${target}): downloading`);
		const res = await fetch(asset.url);
		if (!res.ok) {
			console.error(`download failed: ${asset.url}: HTTP ${res.status}`);
			process.exit(1);
		}
		const bytes = Buffer.from(await res.arrayBuffer());
		const actual = createHash('sha256').update(bytes).digest('hex');
		if (actual !== asset.sha256) {
			console.error(`sha256 mismatch for ${asset.url}: expected ${asset.sha256}, got ${actual}`);
			process.exit(1);
		}
		const tmp = await mkdtemp(join(tmpdir(), 'tenacity-tool-'));
		try {
			const archive = join(tmp, 'a.tar.gz');
			await writeFile(archive, bytes);
			// The archive holds `<name>-<target>/<name>`; `--strip-components` drops the folder.
			await run('tar', ['-xzf', archive, '-C', tmp, '--strip-components=1', '--', `${name}-${target}/${name}`]);
			await chmod(join(tmp, name), 0o755);
			await rename(join(tmp, name), join(outDir, name));
			await writeFile(stamp, `${version}\n${asset.sha256}`);
		} finally {
			await rm(tmp, { recursive: true, force: true });
		}
	}
}
