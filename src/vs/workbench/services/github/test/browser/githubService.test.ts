/*---------------------------------------------------------------------------------------------
 *  Copyright (c) Microsoft Corporation. All rights reserved.
 *  Licensed under the MIT License. See License.txt in the project root for license information.
 *--------------------------------------------------------------------------------------------*/

import { CancellationToken, CancellationTokenSource } from '../../../../../base/common/cancellation.js';
import { isCancellationError } from '../../../../../base/common/errors.js';
import assert from 'assert';
import sinon from 'sinon';
import { Emitter } from '../../../../../base/common/event.js';
import { URI } from '../../../../../base/common/uri.js';
import { mock } from '../../../../../base/test/common/mock.js';
import { ensureNoDisposablesAreLeakedInTestSuite } from '../../../../../base/test/common/utils.js';
import { TestConfigurationService } from '../../../../../platform/configuration/test/common/testConfigurationService.js';
import { GitHubClientOptions } from '../../../../../platform/github/common/githubTypes.js';
import { NullLogService } from '../../../../../platform/log/common/log.js';
import { IProductService } from '../../../../../platform/product/common/productService.js';
import { NullTelemetryService } from '../../../../../platform/telemetry/common/telemetryUtils.js';
import { ITelemetryService, TELEMETRY_SETTING_ID } from '../../../../../platform/telemetry/common/telemetry.js';
import { AuthenticationSession, AuthenticationSessionsChangeEvent, IAuthenticationGetSessionsOptions, IAuthenticationService } from '../../../authentication/common/authentication.js';
import { WorkbenchGitHubService } from '../../browser/githubService.js';
import { getGitHubClientInternals } from '../../../../../platform/github/test/common/githubClientTestUtils.js';

suite('Workbench GitHub service', () => {
	const store = ensureNoDisposablesAreLeakedInTestSuite();
	teardown(() => sinon.restore());
	const cancellationToken = () => CancellationToken.None;

	function session(id = 'session', accountId = 'account', scopes: readonly string[] = ['repo']): AuthenticationSession {
		return { id, accessToken: `token-${id}`, account: { id: accountId, label: accountId }, scopes };
	}

	function clientOptions(sessionId: string): GitHubClientOptions {
		return {
			authorization: { providerId: 'github', sessionId, scopes: ['repo'] },
			apiBaseUri: 'https://api.github.com',
			graphQlUri: 'https://api.github.com/graphql',
		};
	}

	function setup(sessions: AuthenticationSession[] = [session()], telemetryService: ITelemetryService = NullTelemetryService, getSessions?: () => Promise<readonly AuthenticationSession[]>) {
		const changed = store.add(new Emitter<{ providerId: string; label: string; event: AuthenticationSessionsChangeEvent }>());
		const configuration = new TestConfigurationService({ [TELEMETRY_SETTING_ID]: 'all' });
		store.add(configuration.onDidChangeConfigurationEmitter);
		const calls: { providerId: string; options: IAuthenticationGetSessionsOptions | undefined }[] = [];
		const service = store.add(new WorkbenchGitHubService(
			new class extends mock<IAuthenticationService>() {
				override readonly onDidChangeSessions = changed.event;
				override async getSessions(providerId: string, _scopes: readonly string[], options?: IAuthenticationGetSessionsOptions): Promise<readonly AuthenticationSession[]> {
					calls.push({ providerId, options });
					return getSessions ? getSessions() : sessions;
				}
			}(),
			new NullLogService(), telemetryService,
			new class extends mock<IProductService>() {
				override readonly applicationName = 'code-insiders';
				override readonly version = '1.141.0';
				override readonly defaultChatAgent = { chatExtensionId: 'GitHub.copilot-chat', extensionId: 'GitHub.copilot' } as IProductService['defaultChatAgent'];
			}(),
			configuration,
		));
		return { service, sessions, changed, calls, configuration };
	}

	test('the browser binding acquires anonymous API clients locally without account selection', async () => {
		const { service, calls } = setup([]);
		const acquire = sinon.spy(service, 'acquireAnonymousClient');
		const client = store.add(await service.acquireAnonymousApiClient(cancellationToken()));
		const controller = store.add(new CancellationTokenSource());
		controller.cancel();
		await assert.rejects(service.acquireAnonymousApiClient(controller.token), isCancellationError);
		assert.deepStrictEqual({
			wrapped: Object.hasOwn(client, 'object'), acquired: acquire.callCount,
			local: acquire.firstCall.returnValue === client, authenticationCalls: calls,
		}, { wrapped: false, acquired: 1, local: true, authenticationCalls: [] });
	});

	test('the browser binding acquires disposable portable clients locally and reports grant invalidation', async () => {
		const { service, sessions, changed } = setup();
		const client = store.add(await service.acquireAccountApiClient('github', sessions[0], cancellationToken()));
		let invalidations = 0;
		store.add(client.onDidInvalidate(() => invalidations++));
		sessions[0] = { ...sessions[0], scopes: ['repo', 'gist'] };
		changed.fire({ providerId: 'github', label: 'GitHub', event: { added: [], changed: [sessions[0]], removed: [] } });
		assert.deepStrictEqual({
			wrapped: Object.hasOwn(client, 'object'), authorization: client.authorization,
			domains: [typeof client.automations.list, typeof client.tasks.abort, typeof client.repositories.get], invalidations,
		}, {
			wrapped: false, authorization: { providerId: 'github', sessionId: 'session', accountId: 'account', scopes: ['repo'], authorizationServer: undefined },
			domains: ['function', 'function', 'function'], invalidations: 1,
		});
	});

	test('session acquisition preserves a non-repository grant', async () => {
		const explicit = session('explicit', 'other-account', ['read:user']);
		const { service, calls, changed } = setup([session(), explicit]);
		const authorization = { providerId: 'github', sessionId: explicit.id, accountId: explicit.account.id, scopes: explicit.scopes };
		const client = store.add(await service.acquireAccountApiClient('github', explicit, cancellationToken()));
		let invalidated = 0;
		store.add(client.onDidInvalidate(() => invalidated++));
		changed.fire({ providerId: 'github', label: 'GitHub', event: { added: [], changed: [], removed: [explicit] } });
		assert.deepStrictEqual({ authorization: client.authorization, calls, invalidated }, {
			authorization: { ...authorization, authorizationServer: undefined },
			calls: [{ providerId: 'github', options: { silent: true } }],
			invalidated: 1,
		});
	});

	for (const { providerId, issuer } of [
		{ providerId: 'github', issuer: undefined },
		{ providerId: 'github', issuer: URI.parse('https://github.com/login/oauth') },
		{ providerId: 'github-enterprise', issuer: URI.parse('https://tenant.ghe.com') },
	]) {
		test(`session acquisition preserves the ${providerId} grant with issuer ${issuer ?? 'unset'}`, async () => {
			const explicit = { ...session('explicit', 'other-account', ['read:user']), authorizationServer: issuer };
			const { service, calls } = setup([session(), explicit]);
			const client = store.add(await service.acquireAccountApiClient(providerId, explicit, cancellationToken()));

			assert.deepStrictEqual({ authorization: client.authorization, calls }, {
				authorization: {
					providerId, sessionId: explicit.id, accountId: explicit.account.id,
					scopes: ['read:user'], authorizationServer: issuer?.toString(),
				},
				calls: [{ providerId, options: { silent: true } }],
			});
		});
	}

	for (const grant of ['account', 'scopes', 'issuer'] as const) {
		test(`${grant} changes retire only the affected workbench client`, async () => {
			const { service, sessions, changed } = setup([session(), session('peer', 'other-account')]);
			const first = store.add(await service.acquireAccountApiClient('github', sessions[0], cancellationToken()));
			const peer = store.add(service.acquireClient(clientOptions('peer'))).object;
			const invalidations: string[] = [];
			store.add(first.onDidInvalidate(() => invalidations.push('first')));
			store.add(getGitHubClientInternals(peer).onDidInvalidate(() => invalidations.push('peer')));
			sessions[0] = {
				...sessions[0],
				...(grant === 'account' ? { account: { id: 'replacement', label: 'replacement' } }
					: grant === 'scopes' ? { scopes: ['repo', 'gist'] }
						: { authorizationServer: URI.parse('https://github.com/login/oauth') }),
			};
			changed.fire({ providerId: 'github', label: 'GitHub', event: { added: [], removed: [], changed: [sessions[0]] } });
			const retained = store.add(service.acquireClient(clientOptions('peer'))).object;
			assert.deepStrictEqual({ invalidations, retainedPeer: retained === peer }, { invalidations: ['first'], retainedPeer: true });
		});
	}

	test('session acquisition rejects unsupported providers', async () => {
		const { service } = setup([session('selected'), session('other', 'different')]);
		await assert.rejects(service.acquireAccountApiClient('other-provider', session('selected'), cancellationToken()), { kind: 'authentication' });
	});

	test('session acquisition rejects changes to the captured account, scopes, or issuer', async () => {
		const selected = session('selected', 'selected-account', ['read:user']);
		const { service } = setup([selected, session()]);
		for (const captured of [
			{ ...selected, account: { id: 'other-account', label: 'Other Account' } },
			{ ...selected, scopes: ['repo'] },
			{ ...selected, authorizationServer: URI.parse('https://github.com/login/oauth') },
			{ ...selected, id: 'removed-session' },
		]) {
			await assert.rejects(service.acquireAccountApiClient('github', captured, cancellationToken()), { kind: 'authentication' });
		}
	});

	test('session changes invalidate only the affected authorization context', async () => {
		const { service, sessions, changed } = setup([session('first'), session('second', 'other')]);
		const first = store.add(service.acquireClient(clientOptions('first'))).object;
		const second = store.add(service.acquireClient(clientOptions('second'))).object;
		const invalidated: string[] = [];
		store.add(getGitHubClientInternals(first).onDidInvalidate(() => invalidated.push('first')));
		store.add(getGitHubClientInternals(second).onDidInvalidate(() => invalidated.push('second')));
		changed.fire({ providerId: 'github', label: 'GitHub', event: { added: [], changed: [], removed: [sessions[0]] } });
		await assert.rejects(first.credentials.getCredential(cancellationToken()), /disposed/);
		const retained = store.add(service.acquireClient(clientOptions('second'))).object;
		assert.deepStrictEqual({ invalidated, retained: retained === second }, { invalidated: ['first'], retained: true });
	});

});
