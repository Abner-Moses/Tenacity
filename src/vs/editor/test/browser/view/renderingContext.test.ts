/*---------------------------------------------------------------------------------------------
 *  Copyright (c) Microsoft Corporation. All rights reserved.
 *  Licensed under the MIT License. See License.txt in the project root for license information.
 *--------------------------------------------------------------------------------------------*/

import assert from 'assert';
import { mock } from '../../../../base/test/common/mock.js';
import { ensureNoDisposablesAreLeakedInTestSuite } from '../../../../base/test/common/utils.js';
import { HorizontalPosition, HorizontalRange, IViewLines, LineVisibleRanges, RenderingContext } from '../../../browser/view/renderingContext.js';
import { Range } from '../../../common/core/range.js';
import { ViewportData } from '../../../common/viewLayout/viewLinesViewportData.js';
import { IViewLayout, Viewport } from '../../../common/viewModel.js';

suite('RenderingContext', () => {

	ensureNoDisposablesAreLeakedInTestSuite();

	const viewLayout = new class extends mock<IViewLayout>() {
		override getScrollWidth() { return 0; }
		override getScrollHeight() { return 0; }
		override getCurrentViewport() { return new Viewport(0, 0, 0, 0); }
	};
	const viewportData = new class extends mock<ViewportData>() {
		override readonly visibleRange = new Range(1, 1, 3, 1);
		override readonly bigNumbersDelta = 0;
	};

	/** Measures a range on its first line, at `left`, unless that line is `missing`. */
	class TestLines implements IViewLines {
		constructor(private readonly _left: number, private readonly _missing: readonly number[]) { }
		public linesVisibleRangesForRange(range: Range): LineVisibleRanges[] | null {
			return this._missing.includes(range.startLineNumber) ? null : [new LineVisibleRanges(false, range.startLineNumber, [new HorizontalRange(this._left, 1)], false)];
		}
		public visibleRangeForPosition(): HorizontalPosition | null {
			return null;
		}
	}

	const summarize = (result: (LineVisibleRanges[] | null)[]) => result.map(lines => lines?.map(line => `${line.lineNumber}@${line.ranges[0].left}`) ?? null);

	test('linesVisibleRangesForRange merges the DOM lines\' ranges with the GPU lines\'', () => {
		const ctx = new RenderingContext(viewLayout, viewportData, new TestLines(10, [2, 3]), new TestLines(20, [3]));
		const ranges = [1, 2, 3].map(lineNumber => ctx.linesVisibleRangesForRange(new Range(lineNumber, 1, lineNumber, 2), false));
		assert.deepStrictEqual(summarize(ranges), [['1@10', '1@20'], ['2@20'], null]);
	});
});
