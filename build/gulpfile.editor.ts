/*---------------------------------------------------------------------------------------------
 *  Copyright (c) Microsoft Corporation. All rights reserved.
 *  Licensed under the MIT License. See License.txt in the project root for license information.
 *--------------------------------------------------------------------------------------------*/

import path from 'path';
import * as task from './lib/gulp/task.ts';
import * as cp from 'child_process';
import * as monacoapi from './lib/monaco-api.ts';
import * as fs from 'fs';
import { createReporter } from './lib/reporter.ts';

const root = path.dirname(import.meta.dirname);
const standaloneEnumsPath = path.join(root, 'src/vs/editor/common/standalone/standaloneEnums.ts');

task.task('monacodts', task.define('monacodts', () => {
	const result = monacoapi.execute();
	fs.writeFileSync(result.filePath, result.content);
	fs.writeFileSync(standaloneEnumsPath, result.enums);
	return Promise.resolve(true);
}));

task.task('monacodts-check', task.define('monacodts-check', () => {
	const result = monacoapi.execute();
	const currentEnums = fs.readFileSync(standaloneEnumsPath).toString();
	const normalizedCurrentEnums = currentEnums.replace(/\r\n/g, '\n');
	const normalizedGeneratedEnums = result.enums.replace(/\r\n/g, '\n');
	if (!result.isTheSame || normalizedCurrentEnums !== normalizedGeneratedEnums) {
		throw new Error('Monaco declarations are no longer up to date. Run `pnpm run gulp monacodts` and commit the generated files.');
	}
	return Promise.resolve(true);
}));

//#region monaco type checking

export const monacoTypecheckTask = task.define('monaco-typecheck', () => {
	return new Promise((resolve, reject) => {
		const args = ['./node_modules/.bin/tsc6', '-p', './src/tsconfig.monaco.json', '--noEmit'];
		const child = cp.spawn(`node`, args, {
			cwd: path.join(import.meta.dirname, '..'),
			// stdio: [null, 'pipe', 'inherit']
		});
		const errors: string[] = [];
		const reporter = createReporter('monaco');

		let report: NodeJS.ReadWriteStream | undefined;
		const magic = /[\u001b\u009b][[()#;?]*(?:[0-9]{1,4}(?:;[0-9]{0,4})*)?[0-9A-ORZcf-nqry=><]/g; // https://stackoverflow.com/questions/25245716/remove-all-ansi-colors-styles-from-strings

		child.stdout.on('data', data => {
			let str = String(data);
			str = str.replace(magic, '').trim();
			if (str.indexOf('Starting compilation') >= 0 || str.indexOf('File change detected') >= 0) {
				errors.length = 0;
				report = reporter.end(false);

			} else if (str.indexOf('Compilation complete') >= 0) {
				// @ts-ignore
				report.end();

			} else if (str) {
				const match = /(.*\(\d+,\d+\): )(.*: )(.*)/.exec(str);
				if (match) {
					// trying to massage the message so that it matches the gulp-tsb error messages
					// e.g. src/vs/base/common/strings.ts(663,5): error TS2322: Type '1234' is not assignable to type 'string'.
					const fullpath = path.join(root, match[1]);
					const message = match[3];
					reporter(fullpath + message);
				} else {
					reporter(str);
				}
			}
		});
		child.on('exit', resolve);
		child.on('error', reject);
	});
});

//#endregion
