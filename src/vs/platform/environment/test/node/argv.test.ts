/*---------------------------------------------------------------------------------------------
 *  Copyright (c) Microsoft Corporation. All rights reserved.
 *  Licensed under the MIT License. See License.txt in the project root for license information.
 *--------------------------------------------------------------------------------------------*/

import assert from 'assert';
import { ensureNoDisposablesAreLeakedInTestSuite } from '../../../../base/test/common/utils.js';
import { Option, OptionDescriptions, Subcommand, parseArgs, ErrorReporter } from '../../node/argv.js';

function o(description: string, type: 'boolean' | 'string' | 'string[]' = 'string'): Option<any> {
	return {
		description, type
	};
}
function c(description: string, options: OptionDescriptions<any>): Subcommand<any> {
	return {
		description, type: 'subcommand', options
	};
}

suite('parseArgs', () => {
	function newErrorReporter(result: string[] = [], command = ''): ErrorReporter & { result: string[] } {
		const commandPrefix = command ? command + '-' : '';
		return {
			onDeprecatedOption: (deprecatedId) => result.push(`${commandPrefix}onDeprecatedOption ${deprecatedId}`),
			onUnknownOption: (id) => result.push(`${commandPrefix}onUnknownOption ${id}`),
			onEmptyValue: (id) => result.push(`${commandPrefix}onEmptyValue ${id}`),
			onMultipleValues: (id, usedValue) => result.push(`${commandPrefix}onMultipleValues ${id} ${usedValue}`),
			getSubcommandReporter: (c) => newErrorReporter(result, commandPrefix + c),
			result
		};
	}

	function assertParse<T>(options: OptionDescriptions<T>, input: string[], expected: T, expectedErrors: string[]) {
		const errorReporter = newErrorReporter();
		assert.deepStrictEqual(parseArgs(input, options, errorReporter), expected);
		assert.deepStrictEqual(errorReporter.result, expectedErrors);
	}

	test('--no-KEY with boolean no-KEY and string KEY does not trigger empty value error', () => {
		// Regression test for https://github.com/microsoft/vscode/issues/199664
		// '--no-proxy-server' should set 'no-proxy-server=true' without triggering
		// an empty value error for 'proxy-server'
		interface TestArgs {
			'no-proxy-server'?: boolean;
			'proxy-server'?: string;
			_: string[];
		}
		const options = {
			'no-proxy-server': { type: 'boolean' as const },
			'proxy-server': { type: 'string' as const },
			_: { type: 'string[]' as const }
		} as OptionDescriptions<TestArgs>;

		assertParse(options, ['--no-proxy-server'], { 'no-proxy-server': true, _: [] }, []);
		assertParse(options, ['--proxy-server=http://proxy.example.com:8080'], { 'no-proxy-server': false, 'proxy-server': 'http://proxy.example.com:8080', _: [] }, []);
		assertParse(options, ['--no-proxy-server', '--proxy-server=http://proxy.example.com:8080'], { 'no-proxy-server': true, 'proxy-server': 'http://proxy.example.com:8080', _: [] }, []);
		assertParse(options, [], { 'no-proxy-server': false, _: [] }, []);
	});

	test('--no-KEY with boolean no-KEY correctly sets the value to true', () => {
		interface TestArgs {
			'no-foo'?: boolean;
			_: string[];
		}
		const options = {
			'no-foo': { type: 'boolean' as const },
			_: { type: 'string[]' as const }
		} as OptionDescriptions<TestArgs>;

		assertParse(options, ['--no-foo'], { 'no-foo': true, _: [] }, []);
		assertParse(options, [], { 'no-foo': false, _: [] }, []);
	});

	test('subcommands', () => {

		interface TestArgs1 {
			testcmd?: {
				testArg?: string;
				_: string[];
			};
			_: string[];
		}

		const options1 = {
			'testcmd': c('A test command', {
				testArg: o('A test command option'),
				_: { type: 'string[]' }
			}),
			_: { type: 'string[]' }
		} as OptionDescriptions<TestArgs1>;
		assertParse(
			options1,
			['testcmd', '--testArg=foo'],
			{ testcmd: { testArg: 'foo', '_': [] }, '_': [] },
			[]
		);
		assertParse(
			options1,
			['testcmd', '--testArg=foo', '--testX'],
			{ testcmd: { testArg: 'foo', '_': [] }, '_': [] },
			['testcmd-onUnknownOption testX']
		);

		assertParse(
			options1,
			['--testArg=foo', 'testcmd', '--testX'],
			{ testcmd: { testArg: 'foo', '_': [] }, '_': [] },
			['testcmd-onUnknownOption testX']
		);

		assertParse(
			options1,
			['--testArg=foo', 'testcmd'],
			{ testcmd: { testArg: 'foo', '_': [] }, '_': [] },
			[]
		);

		assertParse(
			options1,
			['--testArg', 'foo', 'testcmd'],
			{ testcmd: { testArg: 'foo', '_': [] }, '_': [] },
			[]
		);

		interface TestArgs2 {
			testcmd?: {
				testArg?: string;
				testX?: boolean;
				_: string[];
			};
			testX?: boolean;
			_: string[];
		}

		const options2 = {
			'testcmd': c('A test command', {
				testArg: o('A test command option')
			}),
			testX: { type: 'boolean', global: true, description: '' },
			_: { type: 'string[]' }
		} as OptionDescriptions<TestArgs2>;
		assertParse(
			options2,
			['testcmd', '--testArg=foo', '--testX'],
			{ testcmd: { testArg: 'foo', testX: true, '_': [] }, '_': [] },
			[]
		);
	});

	ensureNoDisposablesAreLeakedInTestSuite();
});
