// Stages everything the packaged app needs into <repo>/.build/stage/{app,node,tools} (tauri.conf.json bundle.resources
// copies these into Contents/Resources). Run after `pnpm run compile`, fetch-node.mjs and fetch-python-tools.mjs.
// Idempotent: wipes the stage first. Usage: node scripts/stage-resources.mjs
// Deploy runs the packages' install scripts, which is how the native addons (node-pty, spdlog, ...) get their build/Release.
// shortcut: macOS only, host arch.
import { execFile } from 'node:child_process';
import { cp, mkdtemp, readdir, readFile, readlink, rename, rm, mkdir, symlink } from 'node:fs/promises';
import { existsSync } from 'node:fs';
import { dirname, join, relative, resolve } from 'node:path';
import { fileURLToPath } from 'node:url';
import { promisify } from 'node:util';

const run = promisify(execFile);
const root = join(dirname(fileURLToPath(import.meta.url)), '..');
const stage = join(root, '.build/stage');
const app = join(stage, 'app');
const need = p => {
	if (!existsSync(join(root, p))) {
		console.error(`missing ${p}: run pnpm run compile, scripts/fetch-node.mjs and scripts/fetch-python-tools.mjs first`);
		process.exit(1);
	}
};
['out/main.js', '.build/node/bin/node', '.build/tools/ruff', '.build/tools/ty'].forEach(need);

await rm(stage, { recursive: true, force: true });
await mkdir(app, { recursive: true });
const copy = (src, dst, filter) => cp(join(root, src), join(app, dst ?? src), { recursive: true, filter });

await copy('out', 'out', p => !p.endsWith('.map'));
for (const f of ['product.json', 'package.json']) await copy(f);

// Built-in extensions: runtime files only (no sources, tests, build config). Dependencies come from `pnpm deploy` below.
const skipDir = new Set(['src', 'test', 'node_modules', 'build', '.vscode', 'extension-browser.webpack.config.js']);
const skipFile = /\.(map|tsbuildinfo)$|^(tsconfig.*\.json|esbuild.*\.mts|cgmanifest\.json|README\.md|CONTRIBUTING\.md)$/;
const notExtensions = new Set(['vscode-api-tests', 'vscode-colorize-tests', 'vscode-colorize-perf-tests', 'types', 'node_modules']);
const extDirs = [];
for (const e of await readdir(join(root, 'extensions'), { withFileTypes: true })) {
	if (!e.isDirectory() || notExtensions.has(e.name) || !existsSync(join(root, 'extensions', e.name, 'package.json'))) continue;
	extDirs.push(`extensions/${e.name}`);
	await copy(`extensions/${e.name}`, undefined, p => {
		const name = p.split('/').pop();
		return p.endsWith(`extensions/${e.name}`) || !(skipFile.test(name) || (skipDir.has(name) && !p.includes('/out/') && !p.includes('/media/')));
	});
}

// Production node_modules per package with dependencies. `pnpm deploy --prod` resolves the closure; only its node_modules is kept.
// The root keeps its own tree. Extensions share one `extensions/node_modules/.pnpm` (their telemetry closure alone is ~100 MB):
// each extension's top-level links are re-pointed into it.
const shared = join(app, 'extensions/node_modules/.pnpm');
const adopt = async (from, to, links) => {
	for (const e of await readdir(from, { withFileTypes: true })) {
		if (e.name.startsWith('.')) continue;
		if (e.isSymbolicLink()) {
			const target = resolve(from, await readlink(join(from, e.name)));
			await symlink(relative(to, join(shared, relative(join(links, '.pnpm'), target))), join(to, e.name));
		} else {
			await mkdir(join(to, e.name), { recursive: true });
			await adopt(join(from, e.name), join(to, e.name), links);
		}
	}
};
const hasDeps = async dir => Object.keys(JSON.parse(await readFile(join(root, dir, 'package.json'), 'utf8')).dependencies ?? {}).length > 0;
const pkgs = ['.', ...extDirs, ...extDirs.map(d => `${d}/server`).filter(d => existsSync(join(root, d, 'package.json')))];
await mkdir(shared, { recursive: true });
for (const dir of pkgs) {
	if (!(await hasDeps(dir))) continue;
	const tmp = await mkdtemp(join(root, '.build/.tmp-deploy-'));
	try {
		await run('pnpm', ['--filter', `./${dir}`, 'deploy', '--prod', '--legacy', tmp], { cwd: root, maxBuffer: 1 << 26 });
		const dest = join(app, dir, 'node_modules');
		if (dir === '.') {
			await rename(join(tmp, 'node_modules'), dest);
		} else {
			for (const k of await readdir(join(tmp, 'node_modules/.pnpm'))) {
				if (!existsSync(join(shared, k))) await rename(join(tmp, 'node_modules/.pnpm', k), join(shared, k));
			}
			await mkdir(dest, { recursive: true });
			await adopt(join(tmp, 'node_modules'), dest, join(tmp, 'node_modules'));
		}
		console.log(`node_modules: ${dir}`);
	} finally {
		await rm(tmp, { recursive: true, force: true });
	}
}

await cp(join(root, '.build/node'), join(stage, 'node'), { recursive: true });
await cp(join(root, '.build/tools'), join(stage, 'tools'), { recursive: true, filter: p => !/\/\.[^/]*$/.test(p) || p.endsWith('/tools') });
const { stdout } = await run('du', ['-sk', stage]);
console.log(`staged ${relative(root, stage)}: ${(Number(stdout.split('\t')[0]) / 1024).toFixed(0)} MB`);
