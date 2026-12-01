#!/usr/bin/env node
/*---------------------------------------------------------------------------------------------
 *  Tenacity — Electron touchpoint inventory.
 *
 *  Scans the upstream code-oss tree and writes a Markdown inventory of every place VS Code
 *  depends on Electron: direct `electron` imports (and which APIs), IPC channels on both sides,
 *  privileged protocol schemes, utility-process forks and native Node addons.
 *
 *  Re-run after every upstream bump and diff the output: anything new is something the Tauri
 *  shim layer has to cover.
 *
 *  Usage: node tenacity/scripts/audit-electron-usage.mjs [repoRoot] > tenacity/docs/electron-api-inventory.md
 *--------------------------------------------------------------------------------------------*/

import { readFileSync, readdirSync, statSync } from 'node:fs';
import { join, relative } from 'node:path';

const root = process.argv[2] ?? new URL('../..', import.meta.url).pathname;
const srcRoot = join(root, 'src');

function* walk(dir) {
	for (const name of readdirSync(dir)) {
		const p = join(dir, name);
		const st = statSync(p);
		if (st.isDirectory()) {
			if (name === 'test' || name === 'node_modules') { continue; }
			yield* walk(p);
		} else if (name.endsWith('.ts') && !name.endsWith('.test.ts') && !name.endsWith('.d.ts')) {
			yield p;
		}
	}
}

const files = [...walk(srcRoot)].map(p => ({ path: relative(root, p), text: readFileSync(p, 'utf8') }));

// ---- 1. Direct electron imports -------------------------------------------------------------
const apiUse = new Map(); // api -> Set(file)
const importingFiles = [];
const importRe = /import\s+(type\s+)?\{([^}]+)\}\s+from\s+'electron'/g;
for (const f of files) {
	const hasImport = /from 'electron'|require\('electron'\)/.test(f.text);
	if (!hasImport) { continue; }
	const apis = new Set();
	for (const m of f.text.matchAll(importRe)) {
		for (let part of m[2].split(',')) {
			part = part.replace(/\btype\b/, '').replace(/\s+as\s+\w+/, '').trim();
			if (part) { apis.add(part); }
		}
	}
	if (/import \* as electron from 'electron'/.test(f.text)) {
		for (const m of f.text.matchAll(/\belectron\.(\w+)/g)) { apis.add(m[1]); }
	}
	if (/require\('electron'\)/.test(f.text)) {
		const m = f.text.match(/const\s*\{([^}]+)\}\s*=\s*require\('electron'\)/);
		if (m) { m[1].split(',').map(s => s.trim()).filter(Boolean).forEach(a => apis.add(a)); }
	}
	importingFiles.push({ path: f.path, apis: [...apis].sort() });
	for (const a of apis) {
		if (!apiUse.has(a)) { apiUse.set(a, new Set()); }
		apiUse.get(a).add(f.path);
	}
}

// ---- 2. IPC channels ------------------------------------------------------------------------
const mainChannels = new Map();      // channel -> kind
const rendererChannels = new Map();  // channel -> Set(kind)
const add = (map, ch, kind) => { if (!map.has(ch)) { map.set(ch, new Set()); } map.get(ch).add(kind); };
for (const f of files) {
	for (const m of f.text.matchAll(/validatedIpcMain\.(on|once|handle)\('([^']+)'/g)) { add(mainChannels, m[2], m[1]); }
	for (const m of f.text.matchAll(/ipcRenderer\.(send|invoke|on|once|sendSync|postMessage)\(\s*'([^']+)'/g)) { add(rendererChannels, m[2], m[1]); }
	for (const m of f.text.matchAll(/webContents\.send\(\s*'([^']+)'/g)) { add(rendererChannels, m[1], 'main→renderer'); }
	for (const m of f.text.matchAll(/(?:win|window|this\._win|this\.win)\.(?:webContents\.)?send\(\s*'([^']+)'/g)) { add(rendererChannels, m[1], 'main→renderer'); }
	for (const m of f.text.matchAll(/\.sendWhenReady\(\s*'([^']+)'/g)) { add(rendererChannels, m[1], 'main→renderer'); }
}
const proxyChannels = new Set();
for (const f of files.filter(f => f.path.includes('electron-main'))) {
	for (const m of f.text.matchAll(/registerChannel\('([^']+)'/g)) { proxyChannels.add(m[1]); }
}

// ---- 3. Protocols ---------------------------------------------------------------------------
const protocols = [];
for (const f of files) {
	for (const m of f.text.matchAll(/protocol\.(registerFileProtocol|registerBufferProtocol|registerStringProtocol|handle|interceptFileProtocol)\(\s*([^,]+),/g)) {
		protocols.push({ file: f.path, method: m[1], scheme: m[2].trim() });
	}
}

// ---- 4. Utility processes / forks ------------------------------------------------------------
const procs = [];
for (const f of files) {
	if (/new (Window)?UtilityProcess\(/.test(f.text)) { procs.push({ file: f.path, kind: 'UtilityProcess (electron utilityProcess.fork)' }); }
	if (/new UtilityProcessServer\(/.test(f.text)) { procs.push({ file: f.path, kind: 'UtilityProcessServer (child side, uses process.parentPort)' }); }
	if (/\bcp\.fork\(|\bfork\(uninstallHook/.test(f.text)) { procs.push({ file: f.path, kind: 'child_process.fork' }); }
}

// ---- 5. Native addons ------------------------------------------------------------------------
const pkg = JSON.parse(readFileSync(join(root, 'package.json'), 'utf8'));
const nativeCandidates = ['@parcel/watcher', '@vscode/deviceid', '@vscode/fs-copyfile', '@vscode/native-watchdog', '@vscode/policy-watcher',
	'@vscode/ripgrep-universal', '@vscode/spdlog', '@vscode/sqlite3', '@vscode/sudo-prompt', '@vscode/windows-mutex', '@vscode/windows-process-tree',
	'@vscode/windows-registry', 'kerberos', 'native-is-elevated', 'native-keymap', 'node-pty'];
const natives = nativeCandidates.filter(n => pkg.dependencies?.[n] || pkg.optionalDependencies?.[n]).map(n => ({
	name: n,
	version: pkg.dependencies?.[n] ?? pkg.optionalDependencies?.[n],
	users: files.filter(f => f.text.includes(`'${n}'`)).map(f => f.path),
}));

// ---- 6. Layer sizes --------------------------------------------------------------------------
const layers = ['common', 'browser', 'node', 'worker', 'electron-main', 'electron-browser', 'electron-utility'];
const layerStats = layers.map(l => {
	const inLayer = files.filter(f => f.path.split('/').includes(l));
	return { layer: l, files: inLayer.length, loc: inLayer.reduce((n, f) => n + f.text.split('\n').length, 0) };
});

// ---- Output ----------------------------------------------------------------------------------
const out = [];
const p = s => out.push(s);
p('# Electron API inventory (generated)');
p('');
p(`Generated by \`tenacity/scripts/audit-electron-usage.mjs\` against upstream \`${pkg.version}\` (Electron ${pkg.nativeBuild?.target ?? '?'}). Do not edit by hand.`);
p('');
p('## Source layers (non-test .ts)');
p('');
p('| layer | files | LOC |');
p('|---|---:|---:|');
for (const s of layerStats) { p(`| ${s.layer} | ${s.files} | ${s.loc.toLocaleString('en-US')} |`); }
p('');
p(`## Electron APIs by usage (${apiUse.size} distinct, ${importingFiles.length} files)`);
p('');
p('| API | # files | files |');
p('|---|---:|---|');
for (const [api, set] of [...apiUse].sort((a, b) => b[1].size - a[1].size || a[0].localeCompare(b[0]))) {
	p(`| \`${api}\` | ${set.size} | ${[...set].map(s => s.replace(/^src\/vs\//, '')).join('<br>')} |`);
}
p('');
p('## Files importing `electron`');
p('');
for (const f of importingFiles.sort((a, b) => a.path.localeCompare(b.path))) { p(`- \`${f.path}\` — ${f.apis.map(a => `\`${a}\``).join(', ') || '(types / namespace only)'}`); }
p('');
p('## IPC: channels handled by main (`validatedIpcMain`)');
p('');
for (const [ch, kinds] of [...mainChannels].sort()) { p(`- \`${ch}\` (${[...kinds].join(', ')})`); }
p('');
p('## IPC: named channels used by renderer / pushed from main');
p('');
for (const [ch, kinds] of [...rendererChannels].sort()) { p(`- \`${ch}\` (${[...kinds].join(', ')})`); }
p('');
p('## IPC: ProxyChannel services exposed by main over `vscode:message`');
p('');
p([...proxyChannels].sort().map(c => `\`${c}\``).join(', '));
p('');
p('## Custom protocol handlers');
p('');
for (const x of protocols) { p(`- \`${x.scheme}\` via \`${x.method}\` — \`${x.file}\``); }
p('');
p('## Process spawning');
p('');
for (const x of procs) { p(`- ${x.kind} — \`${x.file}\``); }
p('');
p('## Native Node addons');
p('');
p('| module | version | used by |');
p('|---|---|---|');
for (const n of natives) { p(`| \`${n.name}\` | ${n.version} | ${n.users.map(u => `\`${u.replace(/^src\/vs\//, '')}\``).join('<br>') || '(build/extension only)'} |`); }
p('');
process.stdout.write(out.join('\n'));
