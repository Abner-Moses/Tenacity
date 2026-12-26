/*---------------------------------------------------------------------------------------------
 *  Copyright (c) Microsoft Corporation. All rights reserved.
 *  Licensed under the MIT License. See License.txt in the project root for license information.
 *--------------------------------------------------------------------------------------------*/

import esbuild from 'esbuild';
import type { Duplex } from 'stream';
import Vinyl from 'vinyl';
import { mapStream } from './streams.ts';
import { getCompilerOptionsFromTsConfig, getTargetStringFromTsConfig } from './tsconfigUtils.ts';

/**
 * Transpiles the TypeScript files of a project to ES modules with inline source maps, without type checking.
 * Declaration files have no output.
 */
export function createTranspileStream(projectPath: string, onError: (message: string) => void): Duplex {
	const options: esbuild.TransformOptions = {
		target: [getTargetStringFromTsConfig(projectPath)],
		loader: 'ts',
		format: 'esm',
		sourcemap: 'inline',
		tsconfigRaw: JSON.stringify({ compilerOptions: getCompilerOptionsFromTsConfig(projectPath) }),
		supported: { 'class-static-blocks': false } // SEE https://github.com/evanw/esbuild/issues/3823
	};

	return mapStream<Vinyl, Vinyl>((file, done) => {
		if (!file.contents || file.path.endsWith('.d.ts')) {
			done();
			return;
		}
		esbuild.transform(file.contents as Buffer, { ...options, sourcefile: file.path }).then(result => {
			done(undefined, new Vinyl({
				path: file.path.replace(/\.ts$/, '.js'),
				base: file.base,
				contents: Buffer.from(result.code),
			}));
		}, err => {
			onError(err.message);
			done();
		});
	});
}
