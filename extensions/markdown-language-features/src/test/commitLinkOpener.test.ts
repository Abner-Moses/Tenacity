/*---------------------------------------------------------------------------------------------
 *  Copyright (c) Microsoft Corporation. All rights reserved.
 *  Licensed under the MIT License. See License.txt in the project root for license information.
 *--------------------------------------------------------------------------------------------*/

import * as assert from 'assert';
import 'mocha';
import { normalizeGitRemoteUrl, parseGitCommitTarget } from '../preview/commitLinkOpener';

suite('Markdown commit links', () => {
	test('parses commit: links', () => {
		assert.deepStrictEqual(parseGitCommitTarget('commit:abc1234'), { sha: 'abc1234', pathHint: undefined });
		assert.strictEqual(parseGitCommitTarget('commit:xyz'), undefined);
	});

	test('parses web commit URLs', () => {
		assert.deepStrictEqual(parseGitCommitTarget('https://GitHub.com/owner/repo.git/commit/abc1234'), {
			repository: 'github.com/owner/repo',
			pathHint: undefined,
			sha: 'abc1234',
		});
		assert.strictEqual(parseGitCommitTarget('https://github.com/owner/repo/commit/'), undefined);
		assert.strictEqual(parseGitCommitTarget('https://github.com/owner/repo/issues/1'), undefined);
	});

	test('normalizes remotes', () => {
		assert.strictEqual(normalizeGitRemoteUrl('git@github.com:owner/repo.git'), 'github.com/owner/repo');
		assert.strictEqual(normalizeGitRemoteUrl('https://github.com/owner/repo'), 'github.com/owner/repo');
	});
});
