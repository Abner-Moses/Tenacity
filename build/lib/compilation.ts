/*---------------------------------------------------------------------------------------------
 *  Copyright (c) Microsoft Corporation. All rights reserved.
 *  Licensed under the MIT License. See License.txt in the project root for license information.
 *--------------------------------------------------------------------------------------------*/

import { through } from './streams.ts';
import duplexer from 'duplexer';
import fs from 'fs';
import { gulp, bom } from './gulp/facade.ts';
import path from 'path';
import { createReporter } from './reporter.ts';
import * as util from './util.ts';
import fancyLog from 'fancy-log';
import ansiColors from 'ansi-colors';
import os from 'os';
import File from 'vinyl';
import * as task from './gulp/task.ts';
import ts from 'typescript';
import watch from './watch/index.ts';
import { createTranspileStream } from './tsb.ts';
import { createTsgoStream, spawnTsgo } from './tsgo.ts';
import { apiProposalNamesSource, checkApiProposalNames, generateApiProposalNames } from './apiProposalNames.ts';


import { extractExtensionPointNamesFromFile } from './extractExtensionPoints.ts';


// --- gulp-tsb: compile and transpile --------------------------------

const reporter = createReporter();

function createCompile(projectPath: string): NodeJS.ReadWriteStream {
	const tsFilter = util.filter(data => /\.ts$/.test(data.path));
	const isUtf8Test = (f: File) => /(\/|\\)test(\/|\\).*utf8/.test(f.path);
	const isRuntimeJs = (f: File) => f.path.endsWith('.js') && !f.path.includes('fixtures');

	const input = through();
	const output = input
		.pipe(util.$if(isUtf8Test, bom())) // this is required to preserve BOM in test files that loose it otherwise
		.pipe(util.$if(isRuntimeJs, util.appendOwnPathSourceURL()))
		.pipe(tsFilter)
		.pipe(createTranspileStream(projectPath, err => reporter(err)))
		.pipe(tsFilter.restore)
		.pipe(reporter.end(true));

	return duplexer(input, output);
}

export function compileTask(src: string, out: string): task.Task {

	const task = async () => {

		if (os.totalmem() < 4_000_000_000) {
			throw new Error('compilation requires 4GB of RAM');
		}

		const projectPath = path.join(import.meta.dirname, '../../', src, 'tsconfig.json');
		const srcPipe = gulp.src(`${src}/**`, { base: `${src}` });
		const emit = util.streamToPromise(srcPipe
			.pipe(createCompile(projectPath))
			.pipe(gulp.dest(out)));

		const typecheck = spawnTsgo(projectPath, { taskName: `compile-${path.basename(src)}`, noEmit: true });

		await Promise.all([emit, typecheck]);
	};

	task.taskName = `compile-${path.basename(src)}`;
	return task;
}

export function watchTypeCheckTask(src: string): task.Task {
	return task.define(`watch-typecheck-${path.basename(src)}`, () => {
		const projectPath = path.join(import.meta.dirname, '../../', src, 'tsconfig.json');
		const watchInput = watch(`${src}/**`, { base: src, readDelay: 200 });
		const tsgoStream = watchInput.pipe(util.debounce(() => {
			const stream = createTsgoStream(projectPath, { taskName: 'watch-client-noEmit', noEmit: true });
			const result = through();
			stream.on('end', () => {
				result.emit('end');
			});
			stream.on('error', err => {
				reporter(err);
				fancyLog.error(ansiColors.red('[tsgo] watch-client-noEmit failed'));
				result.emit('end');
			});
			return result.pipe(reporter.end(false));
		}));
		return tsgoStream;
	});
}

function createApiProposalNamesGenerator() {
	let eol: string;

	try {
		const src = fs.readFileSync('src/vs/platform/extensions/common/extensionsApiProposals.ts', 'utf-8');
		const match = /\r?\n/m.exec(src);
		eol = match ? match[0] : os.EOL;
	} catch {
		eol = os.EOL;
	}

	const proposalFiles: string[] = [];

	const input = through();
	const output = input
		.pipe(through((f: File) => {
			proposalFiles.push(f.path);
		}, function () {
			const contents = generateApiProposalNames(proposalFiles, eol);

			const filePath = 'vs/platform/extensions/common/extensionsApiProposals.ts';
			try {
				const existing = fs.readFileSync(path.join('src', filePath), 'utf-8');
				if (existing === contents) {
					this.emit('end');
					return;
				}
			} catch {
				// File doesn't exist yet, emit it
			}
			this.emit('data', new File({
				path: filePath,
				contents: Buffer.from(contents)
			}));
			this.emit('end');
		}));

	return duplexer(input, output);
}

const apiProposalNamesReporter = createReporter('api-proposal-names');

export const checkApiProposalNamesTask = task.define('check-api-proposal-names', async () => {
	checkApiProposalNames(process.cwd());
});

export const compileApiProposalNamesTask = task.define('compile-api-proposal-names', () => {
	return gulp.src(apiProposalNamesSource)
		.pipe(createApiProposalNamesGenerator())
		.pipe(gulp.dest('src'))
		.pipe(apiProposalNamesReporter.end(true));
});

function generateExtensionPointNames() {
	const collectedNames: string[] = [];

	const input = through();
	const output = input
		.pipe(through(function (file: File) {
			const contents = file.contents?.toString('utf-8');
			if (contents && contents.includes('registerExtensionPoint')) {
				const sourceFile = ts.createSourceFile(file.path, contents, ts.ScriptTarget.Latest, true);
				collectedNames.push(...extractExtensionPointNamesFromFile(sourceFile));
			}
		}, function () {
			collectedNames.sort();
			const content = JSON.stringify(collectedNames, undefined, '\t') + '\n';
			const filePath = 'vs/workbench/services/extensions/common/extensionPoints.json';
			try {
				const existing = fs.readFileSync(path.join('src', filePath), 'utf-8');
				if (existing.replace(/\r\n/g, '\n') === content) {
					this.emit('end');
					return;
				}
			} catch {
				// File doesn't exist yet, emit it
			}
			this.emit('data', new File({
				path: filePath,
				contents: Buffer.from(content)
			}));
			this.emit('end');
		}));

	return duplexer(input, output);
}

const extensionPointNamesReporter = createReporter('extension-point-names');

export const compileExtensionPointNamesTask = task.define('compile-extension-point-names', () => {
	return gulp.src('src/vs/workbench/**/*.ts')
		.pipe(generateExtensionPointNames())
		.pipe(gulp.dest('src'))
		.pipe(extensionPointNamesReporter.end(true));
});

export const watchExtensionPointNamesTask = task.define('watch-extension-point-names', () => {
	const task = () => gulp.src('src/vs/workbench/**/*.ts')
		.pipe(generateExtensionPointNames())
		.pipe(extensionPointNamesReporter.end(true));

	return watch('src/vs/workbench/**/*.ts', { readDelay: 200 })
		.pipe(util.debounce(task))
		.pipe(gulp.dest('src'));
});

export const watchApiProposalNamesTask = task.define('watch-api-proposal-names', () => {
	const task = () => gulp.src(apiProposalNamesSource)
		.pipe(createApiProposalNamesGenerator())
		.pipe(apiProposalNamesReporter.end(true));

	return watch(apiProposalNamesSource, { readDelay: 200 })
		.pipe(util.debounce(task))
		.pipe(gulp.dest('src'));
});

// Codicons
const root = path.dirname(path.dirname(import.meta.dirname));
const codiconSource = path.join(root, 'node_modules', '@vscode', 'codicons', 'dist', 'codicon.ttf');
const codiconDest = path.join(root, 'src', 'vs', 'base', 'browser', 'ui', 'codicons', 'codicon', 'codicon.ttf');

function copyCodiconsImpl() {
	try {
		if (fs.existsSync(codiconSource)) {
			fs.mkdirSync(path.dirname(codiconDest), { recursive: true });
			fs.copyFileSync(codiconSource, codiconDest);
		} else {
			fancyLog(ansiColors.red('[codicons]'), `codicon.ttf not found in node_modules. Please run 'pnpm install' to install dependencies.`);
		}
	} catch (e) {
		fancyLog(ansiColors.red('[codicons]'), `Error copying codicon.ttf: ${e}`);
	}
}

export const copyCodiconsTask = task.define('copy-codicons', () => {
	copyCodiconsImpl();
	return Promise.resolve();
});
task.task(copyCodiconsTask);

export const watchCodiconsTask = task.define('watch-codicons', () => {
	copyCodiconsImpl();
	return watch('node_modules/@vscode/codicons/dist/**', { readDelay: 200 })
		.on('data', () => copyCodiconsImpl());
});
task.task(watchCodiconsTask);
