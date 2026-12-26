/*---------------------------------------------------------------------------------------------
 *  Copyright (c) Microsoft Corporation. All rights reserved.
 *  Licensed under the MIT License. See License.txt in the project root for license information.
 *--------------------------------------------------------------------------------------------*/

// Increase max listeners for event emitters
import { EventEmitter } from 'events';
EventEmitter.defaultMaxListeners = 100;

import { through, merge } from './lib/streams.ts';
import fancyLog from 'fancy-log';
import * as fs from 'fs';
import { gulp, filter } from './lib/gulp/facade.ts';
import * as path from 'path';
import * as ext from './lib/extensions.ts';
import * as task from './lib/gulp/task.ts';
import { createTsgoStream, spawnTsgo } from './lib/tsgo.ts';
import { getCompilerOptionsFromTsConfig } from './lib/tsconfigUtils.ts';
import * as util from './lib/util.ts';
import watcher from './lib/watch/index.ts';
import { BuildLifecycle } from './lib/buildEvents.ts';

const root = path.dirname(import.meta.dirname);

// Tracks active extension compilations to emit aggregate
// "Starting compilation" / "Finished compilation" messages
// that the problem matcher in tasks.json relies on.
const extensionCompilation = new BuildLifecycle(
	() => fancyLog('Starting compilation'),
	() => fancyLog('Finished compilation'),
);

// To save 250ms for each gulp startup, we are caching the result here
// const compilations = glob.sync('**/tsconfig.json', {
// 	cwd: extensionsPath,
// 	ignore: ['**/out/**', '**/node_modules/**']
// });
const compilations = [
	'extensions/configuration-editing/tsconfig.json',
	'extensions/cpp/tsconfig.json',
	'extensions/css-language-features/client/tsconfig.json',
	'extensions/css-language-features/server/tsconfig.json',
	'extensions/debug-auto-launch/tsconfig.json',
	'extensions/debug-server-ready/tsconfig.json',
	'extensions/emmet/tsconfig.json',
	'extensions/extension-editing/tsconfig.json',
	'extensions/git/tsconfig.json',
	'extensions/git-base/tsconfig.json',
	'extensions/html-language-features/client/tsconfig.json',
	'extensions/html-language-features/server/tsconfig.json',
	'extensions/ipynb/tsconfig.json',
	'extensions/json-language-features/client/tsconfig.json',
	'extensions/json-language-features/server/tsconfig.json',
	'extensions/markdown-language-features/tsconfig.json',
	'extensions/markdown-math/tsconfig.json',
	'extensions/merge-conflict/tsconfig.json',
	'extensions/terminal-suggest/tsconfig.json',
	'extensions/notebook-renderers/tsconfig.json',
	'extensions/npm/tsconfig.json',
	'extensions/pdf-preview/tsconfig.json',
	'extensions/php-language-features/tsconfig.json',
	'extensions/python/tsconfig.json',
	'extensions/references-view/tsconfig.json',
	'extensions/rust/tsconfig.json',
	'extensions/search-result/tsconfig.json',
	'extensions/typescript-language-features/web/tsconfig.json',
	'extensions/typescript-language-features/tsconfig.json',
	'extensions/vscode-api-tests/tsconfig.json',
	'extensions/vscode-colorize-tests/tsconfig.json',
	'extensions/vscode-colorize-perf-tests/tsconfig.json',

	'.vscode/extensions/vscode-selfhost-import-aid/tsconfig.json',
];

export function createExtensionTasks(tsconfigFile: string, repoRoot = root) {
	const absolutePath = path.join(repoRoot, tsconfigFile);
	const relativeDirname = path.dirname(tsconfigFile.replace(/^(.*\/)?extensions\//i, ''));

	const name = relativeDirname.replace(/\//g, '-');

	const srcRoot = path.dirname(tsconfigFile);
	const srcBase = path.join(repoRoot, srcRoot, 'src');
	const src = path.join(srcBase, '**');
	const srcOpts = { cwd: repoRoot, base: srcBase, dot: true };

	const out = getCompilerOptionsFromTsConfig(absolutePath).outDir ?? path.join(repoRoot, srcRoot, 'out');
	const tsBuildInfoFile = path.join(path.dirname(absolutePath), path.basename(absolutePath, '.json') + '.tsbuildinfo');

	const cleanTask = task.define(`clean-extension-${name}`, async () => {
		await util.rimraf(out)();
		fs.rmSync(tsBuildInfoFile, { force: true });
	});

	const compileTask = task.define(`compile-extension:${name}`, task.series(cleanTask, async () => {
		const nonts = gulp.src(src, srcOpts).pipe(filter(['**', '!**/*.{ts,mts,cts}'], { dot: true }));
		const copyNonTs = util.streamToPromise(nonts.pipe(gulp.dest(out)));
		const tsgo = spawnTsgo(absolutePath, { taskName: 'extensions' });

		await Promise.all([copyNonTs, tsgo]);
	}));

	const watchTask = task.define(`watch-extension:${name}`, task.series(cleanTask, () => {
		const nonts = gulp.src(src, srcOpts).pipe(filter(['**', '!**/*.{ts,mts,cts}'], { dot: true }));
		const watchInput = watcher(path.relative(repoRoot, src).split(path.sep).join('/'), { ...srcOpts, ...{ readDelay: 200 } });
		const watchNonTs = watchInput.pipe(filter(['**', '!**/*.{ts,mts,cts}'], { dot: true })).pipe(gulp.dest(out));
		const tsgoStream = watchInput.pipe(util.debounce(() => {
			const onExtensionCompilationEnd = extensionCompilation.start();
			const stream = createTsgoStream(absolutePath, { taskName: 'extensions' });
			// Wrap in a result stream that always emits 'end' (even on
			// error) so the debounce resets to idle and can process future
			// file changes. Errors from tsgo (e.g. type errors causing a
			// non-zero exit code) are already reported by spawnTsgo's
			// runReporter, so swallowing the stream error is safe.
			const result = through();
			stream.on('end', () => {
				onExtensionCompilationEnd();
				result.emit('end');
			});
			stream.on('error', () => {
				onExtensionCompilationEnd(true);
				result.emit('end');
			});
			return result;
		}, 200));
		const watchStream = merge(nonts.pipe(gulp.dest(out)), watchNonTs, tsgoStream);

		return watchStream;
	}));

	// Tasks
	task.task(compileTask);
	task.task(watchTask);

	return { compileTask, watchTask };
}

const tasks = compilations.map(tsconfigFile => createExtensionTasks(tsconfigFile));

export const compileExtensionsTask = task.define('compile-extensions', task.parallel(...tasks.map(t => t.compileTask)));
task.task(compileExtensionsTask);

export const watchExtensionsTask = task.define('watch-extensions', task.parallel(...tasks.map(t => t.watchTask)));
task.task(watchExtensionsTask);

//#region Extension media

export const compileExtensionMediaTask = task.define('compile-extension-media', () => ext.buildExtensionMedia(false));
task.task(compileExtensionMediaTask);

export const watchExtensionMedia = task.define('watch-extension-media', () => ext.buildExtensionMedia(true));
task.task(watchExtensionMedia);

//#endregion
