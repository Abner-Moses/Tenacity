// Builds `Tenacity.app` and the .dmg: `cargo tauri build --bundles app`, then copies .build/stage/{app,node,tools}
// into Contents/Resources with `ditto` (keeps symlinks) and makes the .dmg with hdiutil. Run stage-resources.mjs first.
// Why not tauri's `bundle.resources` / `--bundles dmg`: the bundler drops every symlink, which breaks pnpm's node_modules.
// shortcut: macOS only, unsigned (ad-hoc), host arch.
import { spawnSync } from 'node:child_process';
import { existsSync } from 'node:fs';
import { mkdir, mkdtemp, rm, symlink } from 'node:fs/promises';
import { homedir } from 'node:os';
import { dirname, join } from 'node:path';
import { fileURLToPath } from 'node:url';

// Streams output (a release build takes minutes) and fails on a non-zero exit.
const run = (cmd, args, opts) => {
	const r = spawnSync(cmd, args, { stdio: 'inherit', ...opts });
	if (r.status !== 0) {
		throw new Error(`${cmd} ${args.join(' ')} failed: ${r.error ?? `exit ${r.status}`}`);
	}
};
const root = join(dirname(fileURLToPath(import.meta.url)), '..');
const stage = join(root, '.build/stage');
if (!existsSync(join(stage, 'app'))) {
	console.error('missing .build/stage: run scripts/stage-resources.mjs first');
	process.exit(1);
}
// Keeps the builder's home and checkout paths out of the binary's panic messages (cargo's `trim-paths` is still unstable).
// The encoded form (0x1f-separated) allows spaces in paths; cargo reads it instead of RUSTFLAGS, so carry existing flags over.
const rustflags = process.env.CARGO_ENCODED_RUSTFLAGS?.split('\x1f') ?? process.env.RUSTFLAGS?.split(' ') ?? [];
rustflags.push(`--remap-path-prefix=${process.env.CARGO_HOME ?? join(homedir(), '.cargo')}=/cargo`, `--remap-path-prefix=${root}=/tenacity`);
const env = { ...process.env, CARGO_ENCODED_RUSTFLAGS: rustflags.filter(Boolean).join('\x1f') };
run('cargo', ['tauri', 'build', '--bundles', 'app', '--', '--locked'], { cwd: root, env });
const out = join(root, 'target/release/bundle');
const appDir = join(out, 'macos/Tenacity.app');
// shortcut: Tauri's bundler drops symlinks, so resources are copied after the build; signing must run after this copy.
for (const d of ['app', 'node', 'tools']) {
	await rm(join(appDir, 'Contents/Resources', d), { recursive: true, force: true });
	run('ditto', [join(stage, d), join(appDir, 'Contents/Resources', d)]);
}
// Without a valid seal over the copied resources macOS calls a downloaded app "damaged" and offers no Open Anyway.
// shortcut: ad-hoc signature, replace `-` with a Developer ID and notarize (8.3).
run('codesign', ['--force', '--sign', '-', appDir]);
run('codesign', ['--verify', '--strict', appDir]);
// The dmg holds the app and an /Applications link to drag it onto.
const tmp = await mkdtemp(join(root, '.build/.tmp-dmg-'));
try {
	run('ditto', [appDir, join(tmp, 'Tenacity.app')]);
	await symlink('/Applications', join(tmp, 'Applications'));
	await mkdir(join(out, 'dmg'), { recursive: true });
	const dmg = join(out, 'dmg/Tenacity.dmg');
	run('hdiutil', ['create', '-volname', 'Tenacity', '-srcfolder', tmp, '-format', 'UDZO', '-ov', dmg]);
	console.log(`built ${appDir}\nbuilt ${dmg}`);
} finally {
	await rm(tmp, { recursive: true, force: true });
}
