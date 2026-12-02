/*---------------------------------------------------------------------------------------------
 *  Copyright (c) Microsoft Corporation. All rights reserved.
 *  Licensed under the MIT License. See License.txt in the project root for license information.
 *--------------------------------------------------------------------------------------------*/

import assert from 'assert';
import { isLinux, isWeb } from '../../../../base/common/platform.js';
import { ensureNoDisposablesAreLeakedInTestSuite } from '../../../../base/test/common/utils.js';
import { getMacOSWindowControlsPosition, getWindowControlsStyle, WindowControlsStyle } from '../../common/window.js';
import { TestConfigurationService } from '../../../configuration/test/common/testConfigurationService.js';

suite('window', () => {

	ensureNoDisposablesAreLeakedInTestSuite();

	const snapWaylandTest = isLinux && !isWeb ? test : test.skip;

	snapWaylandTest('uses custom window controls for Snap Wayland by default', () => {
		const configurationService = new TestConfigurationService({});
		assert.strictEqual(getWindowControlsStyle(configurationService, {
			isLinuxSnap: true,
			xdgSessionType: 'wayland',
		}), WindowControlsStyle.CUSTOM);
	});

	snapWaylandTest('Snap Wayland overrides the registered native default with custom controls', () => {
		const configurationService = new class extends TestConfigurationService {
			override inspect<T>(key: string) {
				const inspected = super.inspect<T>(key);
				return key === 'window.controlsStyle'
					? { ...inspected, defaultValue: 'native' as T, value: 'native' as T, userValue: undefined, userLocalValue: undefined }
					: inspected;
			}
		}({});
		assert.strictEqual(getWindowControlsStyle(configurationService, {
			isLinuxSnap: true,
			xdgSessionType: 'wayland',
		}), WindowControlsStyle.CUSTOM);
	});

	snapWaylandTest('preserves explicit Snap Wayland window control choices', () => {
		assert.deepStrictEqual([
			new TestConfigurationService({ window: { controlsStyle: 'native' } }),
			new TestConfigurationService({ window: { controlsStyle: 'custom' } }),
			new TestConfigurationService({ window: { controlsStyle: 'hidden' } }),
			new TestConfigurationService({ window: { titleBarStyle: 'native' } }),
		].map(configurationService => getWindowControlsStyle(configurationService, {
			isLinuxSnap: true,
			xdgSessionType: 'wayland',
		})), [
			WindowControlsStyle.NATIVE,
			WindowControlsStyle.CUSTOM,
			WindowControlsStyle.HIDDEN,
			WindowControlsStyle.NATIVE,
		]);
	});

	test('preserves legacy macOS traffic-light positioning without a fixed inset', () => {
		assert.deepStrictEqual({
			beforeTahoe: [35, 44, 16].map(height => getMacOSWindowControlsPosition(height, '24.0.0')),
			tahoe: [35, 44, 14].map(height => getMacOSWindowControlsPosition(height, '25.0.0')),
		}, {
			beforeTahoe: [{ x: 10, y: 9 }, { x: 15, y: 14 }, null],
			tahoe: [{ x: 11, y: 10 }, { x: 16, y: 15 }, null],
		});
	});

	test('keeps macOS traffic lights horizontally fixed while centering different heights', () => {
		assert.deepStrictEqual({
			beforeTahoe: [35, 44, 35].map(height => getMacOSWindowControlsPosition(height, '24.0.0', 10)),
			tahoe: [35, 44, 35].map(height => getMacOSWindowControlsPosition(height, '25.0.0', 11)),
			zoomedBeforeTahoe: [44, 55, 44].map(height => getMacOSWindowControlsPosition(height, '24.0.0', 15)),
			zoomedTahoe: [44, 55, 44].map(height => getMacOSWindowControlsPosition(height, '25.0.0', 16)),
		}, {
			beforeTahoe: [{ x: 10, y: 9 }, { x: 10, y: 14 }, { x: 10, y: 9 }],
			tahoe: [{ x: 11, y: 10 }, { x: 11, y: 15 }, { x: 11, y: 10 }],
			zoomedBeforeTahoe: [{ x: 15, y: 14 }, { x: 15, y: 19 }, { x: 15, y: 14 }],
			zoomedTahoe: [{ x: 16, y: 15 }, { x: 16, y: 20 }, { x: 16, y: 15 }],
		});
	});

});
