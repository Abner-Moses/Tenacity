/*---------------------------------------------------------------------------------------------
 *  Copyright (c) Microsoft Corporation. All rights reserved.
 *  Licensed under the MIT License. See License.txt in the project root for license information.
 *--------------------------------------------------------------------------------------------*/
/** Node ids from `pytest --collect-only -q`: lines up to the first blank line (the summary follows it). */
export function parseCollect(stdout: string): string[] {
	const ids: string[] = [];
	for (const line of stdout.split(/\r?\n/)) {
		if (!line.trim()) {
			if (ids.length) {
				break;
			}
			continue;
		}
		if (/^[^\s:][^:]*\.py::/.test(line)) {
			ids.push(line.trim());
		}
	}
	return ids;
}

/** "a/test_x.py::Cls::fn[p::q]" -> file, classes, function (the parameter part may contain "::"). */
export function splitNodeId(id: string): { file: string; classes: string[]; fn: string } {
	const bracket = id.indexOf('[');
	const head = bracket < 0 ? id : id.slice(0, bracket);
	const params = bracket < 0 ? '' : id.slice(bracket);
	const [file, ...rest] = head.split('::');
	const fn = (rest.pop() ?? '') + params;
	return { file, classes: rest, fn };
}

export type Outcome = 'passed' | 'failed' | 'errored' | 'skipped';
export interface CaseResult { key: string; outcome: Outcome; message?: string }

const ENTITIES: Record<string, string> = { amp: '&', lt: '<', gt: '>', quot: '"', apos: '\'' };
export function decodeEntities(s: string): string {
	return s.replace(/&(?:#(\d+)|#x([0-9a-fA-F]+)|(\w+));/g, (m, dec, hex, name) =>
		dec ? String.fromCodePoint(+dec) : hex ? String.fromCodePoint(parseInt(hex, 16)) : ENTITIES[name] ?? m);
}

function attrs(s: string): Record<string, string> {
	const out: Record<string, string> = {};
	for (const m of s.matchAll(/([\w:-]+)="([^"]*)"/g)) {
		out[m[1]] = decodeEntities(m[2]);
	}
	return out;
}

/** Key for a node id, matching what a JUnit testcase gives: "a.test_x.Cls::fn[p]". */
export function nodeKey(id: string): string {
	const { file, classes, fn } = splitNodeId(id);
	return [file.replace(/\.py$/, '').split('/').join('.'), ...classes].join('.') + '::' + fn;
}

export function parseJunit(xml: string): CaseResult[] {
	const results: CaseResult[] = [];
	for (const m of xml.matchAll(/<testcase\b([^>]*?)(?:\/>|>([\s\S]*?)<\/testcase>)/g)) {
		const a = attrs(m[1]);
		const body = m[2] ?? '';
		const key = `${a.classname ?? ''}::${a.name ?? ''}`;
		const bad = /<(failure|error|skipped)\b([^>]*?)(?:\/>|>([\s\S]*?)<\/\1>)/.exec(body);
		if (!bad) {
			results.push({ key, outcome: 'passed' });
			continue;
		}
		const message = attrs(bad[2]).message || decodeEntities(bad[3] ?? '').trim();
		results.push({ key, outcome: bad[1] === 'failure' ? 'failed' : bad[1] === 'error' ? 'errored' : 'skipped', message });
	}
	return results;
}
