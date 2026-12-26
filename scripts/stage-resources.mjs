// Stages everything the packaged app needs into <repo>/.build/stage/{app,node,tools} (tauri.conf.json bundle.resources
// copies these into Contents/Resources). Run after `pnpm run compile`, fetch-node.mjs and fetch-python-tools.mjs.
// Idempotent: wipes the stage first. Usage: node scripts/stage-resources.mjs
// Deploy runs the packages' install scripts, which is how the native addons (node-pty, spdlog, ...) get their build/Release.
// shortcut: macOS only, host arch.
import { execFile } from 'node:child_process';
import { cp, mkdtemp, readdir, readFile, readlink, rename, rm, mkdir, symlink, writeFile } from 'node:fs/promises';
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
['out/bootstrap-fork.js', '.build/node/bin/node', '.build/tools/ruff', '.build/tools/ty'].forEach(need);

await rm(stage, { recursive: true, force: true });
await mkdir(app, { recursive: true });
const copy = (src, dst, filter) => cp(join(root, src), join(app, dst ?? src), { recursive: true, filter });

// No tests: nothing loads them at runtime and some bundled tests embed the checkout path.
await copy('out', 'out', p => !/\.(map|tsbuildinfo)$|\.test\.js$/.test(p));
await copy('resources/darwin/bin/tenacity', 'bin/tenacity'); // the `tenacity` shell command links to it (W44)
// compile appends `//# sourceURL=file:///<checkout>/...` to some .js files (dev debugging); drop that last line, it holds the build machine's path.
const stripSourceURL = async dir => {
	for (const f of await readdir(dir, { recursive: true })) {
		if (!f.endsWith('.js')) continue;
		const text = await readFile(join(dir, f), 'utf8');
		const stripped = text.replace(/\n\/\/# sourceURL=file:.*\n?$/, '');
		if (stripped !== text) await writeFile(join(dir, f), stripped);
	}
};
await stripSourceURL(join(app, 'out'));
// The licenses require their text in every copy we hand out.
for (const f of ['product.json', 'package.json', 'LICENSE.txt', 'ThirdPartyNotices.txt', 'resources/licenses']) await copy(f);
// The same for the Rust crates compiled into the app; a crate that ships no license file is listed with its license name.
const metadata = await run('cargo', ['metadata', '--format-version=1', '--locked', '--filter-platform', `${process.arch === 'arm64' ? 'aarch64' : 'x86_64'}-apple-darwin`], { cwd: root, maxBuffer: 1 << 28 });
const crates = [];
for (const c of JSON.parse(metadata.stdout).packages.filter(c => c.source)) {
	const dir = dirname(c.manifest_path);
	const files = (await readdir(dir)).filter(f => /^(licen[cs]e|copying|notice|unlicense)/i.test(f) && !f.endsWith('.rs'));
	const texts = await Promise.all(files.map(f => readFile(join(dir, f), 'utf8').catch(e => { if (e.code === 'EISDIR') return ''; throw e; })));
	crates.push(`${c.name} ${c.version} (${c.license ?? 'see below'})\n${c.repository ?? ''}\n\n${texts.join('\n')}`);
}
await writeFile(join(app, 'resources/licenses/rust-crates.txt'), crates.join(`\n${'='.repeat(80)}\n`));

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
// Moves `from`'s entries into `to`, merging directories (pnpm's hoist dir `.pnpm/node_modules` and scopes recur per extension).
const mergeInto = async (from, to) => {
	await mkdir(to, { recursive: true });
	for (const e of await readdir(from, { withFileTypes: true })) {
		const dst = join(to, e.name);
		if (e.isDirectory() && !e.isSymbolicLink() && (e.name === 'node_modules' || e.name.startsWith('@'))) await mergeInto(join(from, e.name), dst);
		else if (!existsSync(dst)) await rename(join(from, e.name), dst);
	}
};
const hasDeps = async dir => Object.keys(JSON.parse(await readFile(join(root, dir, 'package.json'), 'utf8')).dependencies ?? {}).length > 0;
const pkgs = ['.', 'extensions', ...extDirs, ...extDirs.map(d => `${d}/server`).filter(d => existsSync(join(root, d, 'package.json')))];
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
			await mergeInto(join(tmp, 'node_modules/.pnpm'), shared);
			await mkdir(dest, { recursive: true });
			await adopt(join(tmp, 'node_modules'), dest, join(tmp, 'node_modules'));
		}
		console.log(`node_modules: ${dir}`);
	} finally {
		await rm(tmp, { recursive: true, force: true });
	}
}

// Not needed at runtime: build-machine paths (pnpm store dir), other platforms' binaries, test fixtures.
const prune = ['node_modules/.modules.yaml', 'node_modules/.pnpm/lock.yaml', 'extensions/node_modules/.pnpm/lock.yaml'];
for (const p of prune) await rm(join(app, p), { force: true });
for (const d of await readdir(join(app, 'extensions'))) await rm(join(app, 'extensions', d, 'test-workspace'), { recursive: true, force: true });
const ripgrep = join(app, 'node_modules/@vscode/ripgrep-universal/bin');
for (const d of await readdir(ripgrep).catch(() => [])) if (!d.startsWith('darwin-')) await rm(join(ripgrep, d), { recursive: true, force: true });
// node-gyp build intermediates (they embed the build machine's paths); the .node binaries stay.
await run('find', [join(app, 'node_modules'), join(app, 'extensions/node_modules'), '(', '-name', '.deps', '-o', '-name', 'obj.target', '-o', '-name', 'config.gypi', '-o', '-name', '*.o.d', '-o', '-name', '*.mk', '-o', '-name', 'Makefile', ')', '-prune', '-exec', 'rm', '-rf', '{}', '+']);
await cp(join(root, '.build/node'), join(stage, 'node'), { recursive: true });
await cp(join(root, '.build/tools'), join(stage, 'tools'), { recursive: true, filter: p => !/\/\.[^/]*$/.test(p) || p.endsWith('/tools') });
const { stdout } = await run('du', ['-sk', stage]);
console.log(`staged ${relative(root, stage)}: ${(Number(stdout.split('\t')[0]) / 1024).toFixed(0)} MB`);
