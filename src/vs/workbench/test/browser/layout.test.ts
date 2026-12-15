/*---------------------------------------------------------------------------------------------
 *  Copyright (c) Microsoft Corporation. All rights reserved.
 *  Licensed under the MIT License. See License.txt in the project root for license information.
 *--------------------------------------------------------------------------------------------*/

import assert from 'assert';
import { $, append, setParentFlowTo } from '../../../base/browser/dom.js';
import { Grid, Direction, ISerializableView, ISerializedGrid, ISerializedNode, Orientation, SerializableGrid } from '../../../base/browser/ui/grid/grid.js';
import { LayoutPriority } from '../../../base/browser/ui/splitview/splitview.js';
import { mainWindow } from '../../../base/browser/window.js';
import { DeferredPromise, timeout } from '../../../base/common/async.js';
import { errorHandler, setUnexpectedErrorHandler } from '../../../base/common/errors.js';
import { Emitter, Event } from '../../../base/common/event.js';
import { toDisposable } from '../../../base/common/lifecycle.js';
import { mock } from '../../../base/test/common/mock.js';
import { ensureNoDisposablesAreLeakedInTestSuite } from '../../../base/test/common/utils.js';
import { Layout } from '../../browser/layout.js';
import { Part, updateSashEndpoints } from '../../browser/part.js';
import { IPartsLayoutState, PanelAlignment, Parts, Position } from '../../services/layout/browser/layoutService.js';
import { NullExtensionService } from '../../services/extensions/common/extensions.js';
import { NullTelemetryService } from '../../../platform/telemetry/common/telemetryUtils.js';
import { ViewContainerLocation } from '../../common/views.js';
import '../../browser/media/floatingPanels.css';
import '../../browser/parts/panel/media/panelpart.css';

suite('Workbench layout sash endpoints', () => {
	const store = ensureNoDisposablesAreLeakedInTestSuite();

	function createLayout() {
		const parts = new Map<Parts, Part>();
		const view = (id: Parts) => {
			const part = new class extends mock<Part>() {
				override readonly element = $(`.part.${id.split('.').pop()}`);
				override readonly minimumWidth = 0;
				override readonly maximumWidth = Number.POSITIVE_INFINITY;
				override readonly minimumHeight = 0;
				override readonly maximumHeight = Number.POSITIVE_INFINITY;
				override get onDidChange() { return Event.None; }
				override layout() { }
				override getContainer() { return this.element; }
				override updateStyles() { }
				override toJSON() { return { type: id }; }
			}();
			parts.set(id, part);
			return part;
		};
		const titleBarPartView = view(Parts.TITLEBAR_PART);
		const bannerPartView = view(Parts.BANNER_PART);
		const activityBarPartView = view(Parts.ACTIVITYBAR_PART);
		const sideBarPartView = view(Parts.SIDEBAR_PART);
		const editorPartView = view(Parts.EDITOR_PART);
		const panelPartView = view(Parts.PANEL_PART);
		const auxiliaryBarPartView = view(Parts.AUXILIARYBAR_PART);
		const statusBarPartView = view(Parts.STATUSBAR_PART);
		const layout = store.add(new class extends Layout {
			compact = false;
			override isFloatingPanelsEnabled() { return true; }
			override isModernUICompact() { return this.compact; }
			override isPanelMaximized() { return false; }
			override setAuxiliaryBarMaximized() { return false; }
			override isVisible() { return true; }
			override hasFocus() { return false; }
			protected override getPart(id: Parts) { return parts.get(id)!; }
		}(mainWindow.document.body));
		const root = append(mainWindow.document.body, layout.mainContainer);
		store.add(toDisposable(() => root.remove()));
		root.className = 'monaco-workbench floating-panels panel-position-bottom panel-alignment-center';
		root.style.cssText = 'position: relative; width: 800px; height: 600px; --vscode-panels-spacing: 16px; --vscode-sash-size: 4px; --vscode-sash-hover-size: 4px; --vscode-spacing-size40: 4px; --vscode-spacing-sizeNone: 0px;';
		const grid = store.add(new Grid(titleBarPartView));
		grid.orientation = Orientation.VERTICAL;
		append(root, grid.element);
		grid.layout(800, 600);
		grid.addView(bannerPartView, 24, titleBarPartView, Direction.Down);
		grid.addView(editorPartView, 500, bannerPartView, Direction.Down);
		grid.addView(statusBarPartView, 24, editorPartView, Direction.Down);
		grid.addView(activityBarPartView, 40, editorPartView, Direction.Left);
		grid.addView(sideBarPartView, 160, editorPartView, Direction.Left);
		grid.addView(auxiliaryBarPartView, 160, editorPartView, Direction.Right);
		grid.addView(panelPartView, 200, editorPartView, Direction.Down);
		const values = new Map<string, number | string>();
		Object.assign(layout, {
			workbenchGrid: grid, titleBarPartView, bannerPartView, activityBarPartView, sideBarPartView,
			editorPartView, panelPartView, auxiliaryBarPartView, statusBarPartView,
			stateModel: {
				getRuntimeValue: (key: { name: string; defaultValue: number | string }) => values.get(key.name) ?? key.defaultValue,
				setRuntimeValue: (key: { name: string }, value: number | string) => values.set(key.name, value),
			},
		});
		const endpoints = () => Array.from(grid.element.querySelectorAll<HTMLElement>('.monaco-sash')).map(sash => {
			const bounds = sash.getBoundingClientRect();
			return {
				start: sash.classList.contains('workbench-sash-start-at-gap'),
				end: sash.classList.contains('workbench-sash-end-at-gap'),
				startOffset: sash.style.getPropertyValue('--workbench-sash-start'),
				endOffset: sash.style.getPropertyValue('--workbench-sash-end'),
				bounds: [bounds.left, bounds.top, bounds.right, bounds.bottom],
			};
		});
		updateSashEndpoints(grid.element, true);
		assert.ok(endpoints().some(sash => sash.start || sash.end));
		return { layout, root, grid, endpoints };
	}

	for (const compact of [false, true]) {
		test(`refreshes sash endpoints immediately after panel alignment changes, compact=${compact}`, () => {
			const { layout, root, grid, endpoints } = createLayout();
			layout.compact = compact;
			root.classList.toggle('modern-ui-compact', compact);
			for (const alignment of ['justify', 'right', 'center'] satisfies PanelAlignment[]) {
				layout.setPanelAlignment(alignment);
				const actual = endpoints();
				updateSashEndpoints(grid.element, !compact);
				assert.deepStrictEqual(actual, endpoints(), alignment);
			}
		});

		test(`refreshes sash endpoints immediately after panel position changes, compact=${compact}`, () => {
			const { layout, root, grid, endpoints } = createLayout();
			layout.compact = compact;
			root.classList.toggle('modern-ui-compact', compact);
			for (const position of [Position.RIGHT, Position.TOP, Position.BOTTOM]) {
				layout.setPanelPosition(position);
				const actual = endpoints();
				updateSashEndpoints(grid.element, !compact);
				assert.deepStrictEqual(actual, endpoints(), `${position}`);
			}
		});
	}
});

suite('Workbench layout', () => {
	const store = ensureNoDisposablesAreLeakedInTestSuite();

	interface ILayoutConfiguration {
		readonly sideBar: Position;
		readonly panel: Position;
		readonly alignment: PanelAlignment;
		/** The width of the window and of its bars, 1600, 250 and 260 by default. */
		readonly widths?: { readonly window?: number; readonly sideBar?: number; readonly auxiliaryBar?: number };
	}

	/** The state a window left, to start another window from, as after a reload. */
	interface ISavedLayout {
		readonly runtime: ReadonlyMap<string, unknown>;
		readonly initialization?: ReadonlyMap<string, unknown>;
	}

	function createLayout(configuration: ILayoutConfiguration, saved?: ISavedLayout) {
		const views = new Map<Parts, Part>();
		const visibility: string[] = [];
		const view = (id: Parts, minimumWidth = 0, minimumHeight = 0, maximumWidth = Number.POSITIVE_INFINITY) => {
			const element = $(`.part.${id.split('.').pop()}`);
			const onDidVisibilityChange = store.add(new Emitter<boolean>());
			const part = new class extends mock<Part>() {
				override readonly element = element;
				override readonly minimumWidth = minimumWidth;
				override readonly maximumWidth = maximumWidth;
				override readonly minimumHeight = minimumHeight;
				override readonly maximumHeight = Number.POSITIVE_INFINITY;
				override get onDidChange() { return Event.None; }
				override readonly onDidVisibilityChange = onDidVisibilityChange.event;
				override getId() { return id; }
				override layout() { }
				override setVisible(visible: boolean) {
					visibility.push(`${id.split('.').pop()} ${visible ? 'shows' : 'hides'}`);
					onDidVisibilityChange.fire(visible);
				}
				override getContainer() { return element; }
				override updateStyles() { }
				override toJSON() { return { type: id }; }
			}();
			// The priorities of the real parts: the editor area takes what a window gains or loses first
			const priorities = new Map<Parts, LayoutPriority>([[Parts.EDITOR_PART, LayoutPriority.High], [Parts.SIDEBAR_PART, LayoutPriority.Low], [Parts.AUXILIARYBAR_PART, LayoutPriority.Low]]);
			Object.defineProperty(part, 'priority', { get: () => priorities.get(id) });
			views.set(id, part);
			return part;
		};
		const parts = {
			titleBarPartView: view(Parts.TITLEBAR_PART, 0, 30),
			bannerPartView: view(Parts.BANNER_PART),
			activityBarPartView: view(Parts.ACTIVITYBAR_PART, 48, 0, 48), // fixed, as the real activity bar
			sideBarPartView: view(Parts.SIDEBAR_PART, 170),
			editorPartView: view(Parts.EDITOR_PART, 220),
			panelPartView: view(Parts.PANEL_PART, 300, 77),
			auxiliaryBarPartView: view(Parts.AUXILIARYBAR_PART, 170),
			statusBarPartView: view(Parts.STATUSBAR_PART, 0, 22),
		};
		const runtime = saved ? new Map(saved.runtime) : new Map<string, unknown>([
			['sideBar.position', configuration.sideBar],
			['panel.position', configuration.panel],
			['panel.alignment', configuration.alignment],
			['panel.hidden', false],
			['auxiliaryBar.hidden', false],
		]);
		const initialization = saved?.initialization ? new Map(saved.initialization) : new Map<string, unknown>([['sideBar.size', configuration.widths?.sideBar ?? 250], ['auxiliaryBar.size', configuration.widths?.auxiliaryBar ?? 260], ['panel.size', 200]]);
		const focus = { focused: [] as string[] };
		const layout = store.add(new class extends Layout {
			override isVisible(part: Parts, targetWindow?: Window): boolean {
				return part === Parts.TITLEBAR_PART || super.isVisible(part, targetWindow);
			}
			override hasFocus() { return false; }
			override focusPart(part: Parts) { focus.focused.push(part.split('.').pop()!); }
			override isFloatingPanelsEnabled() { return false; }
			override layout() { (Reflect.get(this, 'workbenchGrid') as SerializableGrid<ISerializableView>).layout(configuration.widths?.window ?? 1600, 900); }
			protected override getPart(id: Parts) { return views.get(id)!; }
			listenToParts() { this.listenToGridPartVisibility(); }
		}(mainWindow.document.body));
		Object.assign(layout, {
			...parts,
			_mainContainerDimension: { width: configuration.widths?.window ?? 1600, height: 900 },
			state: { runtime: { mainWindowFullscreen: false } },
			telemetryService: NullTelemetryService,
			extensionService: new NullExtensionService(),
			// No view containers: the side bar and the panel show and hide empty
			paneCompositeService: { onDidPaneCompositeOpen: Event.None, onDidPaneCompositeClose: Event.None, getActivePaneComposite: () => undefined, getLastActivePaneCompositeId: () => undefined },
			viewDescriptorService: { getViewContainersByLocation: () => [] },
			configurationService: { getValue: () => undefined },
			storageService: { get: () => undefined, store: () => { } },
			stateModel: {
				getRuntimeValue: (key: { name: string; defaultValue: unknown }) => runtime.has(key.name) ? runtime.get(key.name) : key.defaultValue,
				setRuntimeValue: (key: { name: string }, value: unknown) => runtime.set(key.name, value),
				getInitializationValue: (key: { name: string; defaultValue: unknown }) => initialization.get(key.name) ?? key.defaultValue,
				setInitializationValue: (key: { name: string }, value: unknown) => initialization.set(key.name, value),
			},
		});
		layout.listenToParts();
		layout.mainContainer.classList.add(...layout.getLayoutClasses());
		const descriptor = (Reflect.get(layout, 'createGridDescriptor') as () => ISerializedGrid).call(layout);
		const save = (): ISavedLayout => ({ runtime, initialization });
		return { layout, views, descriptor, save, focus, visibility };
	}

	/** The parts of `node`, nested as the grid nests them, marking hidden parts. */
	function shape(node: ISerializedNode): unknown {
		if (node.type === 'leaf') {
			const name = (node.data as { type: string }).type.split('.').pop();
			return node.visible === false ? `(${name})` : name;
		}
		return (node.data as ISerializedNode[]).map(shape);
	}

	function createGridLayout(configuration: ILayoutConfiguration, saved?: ISavedLayout, laidOut = true) {
		const { layout, views, descriptor, save, focus, visibility } = createLayout(configuration, saved);
		const grid = store.add(SerializableGrid.deserialize(descriptor, { fromJSON: ({ type }: { type: Parts }) => views.get(type)! }, { proportionalLayout: false }));
		append(layout.mainContainer, grid.element);
		if (laidOut) {
			grid.layout(configuration.widths?.window ?? 1600, 900);
		}
		Object.assign(layout, { workbenchGrid: grid, initialized: laidOut });
		const middle = () => shape((grid.serialize().root.data as ISerializedNode[])[2]);
		return { layout, grid, middle, save, views, focus, visibility };
	}
	test('hiding the side bar before the first layout does not throw', () => {
		const { layout } = createGridLayout({ sideBar: Position.LEFT, panel: Position.BOTTOM, alignment: 'center' }, undefined, false);

		assert.doesNotThrow(() => layout.setPartHidden(true, Parts.SIDEBAR_PART));
	});

	test('the grid is arranged as the parts are placed by default', () => {
		const { layout, descriptor } = createLayout({ sideBar: Position.LEFT, panel: Position.BOTTOM, alignment: 'center' });
		const bannerFirst = (Reflect.get(layout, 'shouldShowBannerFirst') as () => boolean).call(layout);
		assert.deepStrictEqual(shape(descriptor.root), [
			...(bannerFirst ? ['(banner)', 'titlebar'] : ['titlebar', '(banner)']),
			['activitybar', 'sidebar', ['editor', 'panel'], 'auxiliarybar'],
			'statusbar',
		]);
	});

	test('the grid keeps its shape as the side bar and the panel move', () => {
		const { layout, middle } = createGridLayout({ sideBar: Position.LEFT, panel: Position.BOTTOM, alignment: 'center' });
		const setSideBarPosition = (position: Position) => (Reflect.get(layout, 'setSideBarPosition') as (position: Position) => void).call(layout, position);
		const steps: Record<string, unknown> = {};
		setSideBarPosition(Position.RIGHT);
		steps.sideBarRight = middle();
		layout.setPanelPosition(Position.RIGHT);
		steps.panelRight = middle();
		setSideBarPosition(Position.LEFT);
		steps.sideBarLeft = middle();
		layout.setPanelPosition(Position.LEFT);
		steps.panelLeft = middle();
		layout.setPanelPosition(Position.TOP);
		steps.panelTop = middle();
		layout.setPanelAlignment('justify');
		steps.justified = middle();
		assert.deepStrictEqual(steps, {
			sideBarRight: ['auxiliarybar', ['editor', 'panel'], 'sidebar', 'activitybar'],
			panelRight: ['auxiliarybar', 'editor', 'panel', 'sidebar', 'activitybar'],
			sideBarLeft: ['activitybar', 'sidebar', 'editor', 'panel', 'auxiliarybar'],
			panelLeft: ['activitybar', 'sidebar', 'panel', 'editor', 'auxiliarybar'],
			panelTop: ['activitybar', 'sidebar', ['panel', 'editor'], 'auxiliarybar'],
			justified: ['activitybar', ['panel', ['sidebar', 'editor', 'auxiliarybar']]],
		});
	});

	test('the grid hiding a visible editor area while the panel is hidden opens the panel', () => {
		const { layout, views } = createGridLayout({ sideBar: Position.LEFT, panel: Position.BOTTOM, alignment: 'center' });
		layout.setPartHidden(true, Parts.PANEL_PART);

		views.get(Parts.EDITOR_PART)!.setVisible(false);

		assert.deepStrictEqual({ editor: layout.isVisible(Parts.EDITOR_PART), panel: layout.isVisible(Parts.PANEL_PART) }, { editor: false, panel: true });
	});

	test('the auxiliary bar hides Maximize while any claim is held, and tells only as it starts and stops', () => {
		const { layout } = createGridLayout({ sideBar: Position.LEFT, panel: Position.BOTTOM, alignment: 'center' });
		const events: boolean[] = [];
		store.add(layout.onDidChangeAuxiliaryBarMaximizeHidden(hidden => events.push(hidden)));
		const steps: Record<string, unknown> = { initial: layout.isAuxiliaryBarMaximizeHidden() };
		const first = layout.hideAuxiliaryBarMaximize();
		steps.claimed = layout.isAuxiliaryBarMaximizeHidden();
		const second = layout.hideAuxiliaryBarMaximize();
		first.dispose();
		first.dispose();
		steps.oneLeft = layout.isAuxiliaryBarMaximizeHidden();
		second.dispose();
		steps.released = layout.isAuxiliaryBarMaximizeHidden();
		steps.events = events;
		assert.deepStrictEqual(steps, { initial: false, claimed: true, oneLeft: true, released: false, events: [true, false] });
	});

	suite('parts layout state', () => {

		const configuration: ILayoutConfiguration = { sideBar: Position.LEFT, panel: Position.BOTTOM, alignment: 'center' };

		/** The grid that the layout shows now: applying a state replaces it. */
		function currentGrid(layout: Layout): SerializableGrid<ISerializableView> {
			return Reflect.get(layout, 'workbenchGrid');
		}

		function currentMiddle(layout: Layout): unknown {
			return shape((currentGrid(layout).serialize().root.data as ISerializedNode[])[2]);
		}

		function createStateLayout(saved?: ISavedLayout, layoutConfiguration = configuration) {
			const created = createGridLayout(layoutConfiguration, saved);
			store.add(toDisposable(() => currentGrid(created.layout).dispose()));
			return created;
		}

		test('applies an arrangement of the parts at once, as the window starts with it, without moving the focus', () => {
			const { layout, focus, save, visibility } = createStateLayout();
			const panelPositions: string[] = [];
			store.add(layout.onDidChangePanelPosition(position => panelPositions.push(position)));
			const state: IPartsLayoutState = {
				sideBar: { visible: false, size: 280 },
				panel: { visible: true, size: 320, position: Position.RIGHT, maximized: false },
				auxiliaryBar: { visible: true, size: 300, maximized: false }
			};

			layout.applyPartsLayoutState(state);
			const started = createStateLayout(save());

			assert.deepStrictEqual(
				{ grid: currentGrid(layout).serialize(), state: layout.getPartsLayoutState(), visibility, panelPositions, focused: focus.focused },
				{ grid: currentGrid(started.layout).serialize(), state, visibility: ['sidebar hides'], panelPositions: ['right'], focused: [] }
			);
		});

		test('a maximized secondary side bar hides the other parts, and restoring it shows them as the state arranges them', () => {
			const { layout } = createStateLayout();
			const state: IPartsLayoutState = {
				sideBar: { visible: true, size: 280 },
				panel: { visible: true, size: 250, position: Position.BOTTOM, maximized: false },
				auxiliaryBar: { visible: true, size: 300, maximized: true }
			};

			layout.applyPartsLayoutState(state);
			const maximized = { middle: currentMiddle(layout), state: layout.getPartsLayoutState() };
			layout.toggleMaximizedAuxiliaryBar();
			const restored = { middle: currentMiddle(layout), state: layout.getPartsLayoutState() };

			assert.deepStrictEqual({ maximized, restored }, {
				maximized: { middle: ['activitybar', '(sidebar)', ['(editor)', '(panel)'], 'auxiliarybar'], state },
				restored: { middle: ['activitybar', 'sidebar', ['editor', 'panel'], 'auxiliarybar'], state: { ...state, auxiliaryBar: { ...state.auxiliaryBar, maximized: false } } },
			});
		});

		test('a maximized panel hides the editor area, and restoring it gives the panel its size', () => {
			const { layout } = createStateLayout();
			const state: IPartsLayoutState = {
				sideBar: { visible: true, size: 280 },
				panel: { visible: true, size: 250, position: Position.BOTTOM, maximized: true },
				auxiliaryBar: { visible: false, size: 300, maximized: false }
			};

			layout.applyPartsLayoutState(state);
			const maximized = { panelMaximized: layout.isPanelMaximized(), middle: currentMiddle(layout), state: layout.getPartsLayoutState() };
			layout.toggleMaximizedPanel();
			const restored = { panelMaximized: layout.isPanelMaximized(), middle: currentMiddle(layout), state: layout.getPartsLayoutState() };

			assert.deepStrictEqual({ maximized, restored }, {
				maximized: { panelMaximized: true, middle: ['activitybar', 'sidebar', ['(editor)', 'panel'], '(auxiliarybar)'], state },
				restored: { panelMaximized: false, middle: ['activitybar', 'sidebar', ['editor', 'panel'], '(auxiliarybar)'], state: { ...state, panel: { ...state.panel, maximized: false } } },
			});
		});

		test('restoring a maximized panel on the right takes its room back from the panel, not from the side bars', () => {
			const { layout } = createStateLayout();
			const state: IPartsLayoutState = {
				sideBar: { visible: true, size: 280 },
				panel: { visible: true, size: 320, position: Position.RIGHT, maximized: true },
				auxiliaryBar: { visible: true, size: 300, maximized: false }
			};

			layout.applyPartsLayoutState(state);
			layout.toggleMaximizedPanel();

			assert.deepStrictEqual(layout.getPartsLayoutState(), { ...state, panel: { ...state.panel, maximized: false } });
		});

		test('a state applies as from a window without a maximized part, also while the secondary side bar is maximized', () => {
			const widths = (layout: Layout, views: Map<Parts, Part>) => Object.fromEntries([Parts.SIDEBAR_PART, Parts.EDITOR_PART, Parts.PANEL_PART, Parts.AUXILIARYBAR_PART]
				.map(part => [part.split('.').pop(), currentGrid(layout).isViewVisible(views.get(part)!) ? currentGrid(layout).getViewSize(views.get(part)!).width : 'hidden']));
			const apply = (target: (state: IPartsLayoutState) => IPartsLayoutState, maximizedBefore: boolean) => {
				const { layout, views } = createStateLayout();
				const state = layout.getPartsLayoutState();
				if (maximizedBefore) {
					layout.toggleMaximizedAuxiliaryBar();
				}
				layout.applyPartsLayoutState(target(state));
				return widths(layout, views);
			};
			const targets: Record<string, (state: IPartsLayoutState) => IPartsLayoutState> = {
				widerSideBar: state => ({ ...state, sideBar: { ...state.sideBar, size: 280 } }),
				hiddenSideBar: state => ({ ...state, sideBar: { ...state.sideBar, visible: false } }),
				maximizedPanelOnTheRight: state => ({ ...state, panel: { ...state.panel, position: Position.RIGHT, size: 320, maximized: true } }),
			};

			const fromMaximized = Object.fromEntries(Object.entries(targets).map(([name, target]) => [name, apply(target, true)]));
			const fromNormal = Object.fromEntries(Object.entries(targets).map(([name, target]) => [name, apply(target, false)]));

			assert.deepStrictEqual(fromMaximized, fromNormal);
		});

		test('what had the focus keeps it while its part shows, and the focus goes to the editor when its part hides', () => {
			const { layout, views, focus } = createStateLayout();
			mainWindow.document.body.appendChild(layout.mainContainer);
			store.add(toDisposable(() => layout.mainContainer.remove()));
			const auxiliaryBarButton = append(views.get(Parts.AUXILIARYBAR_PART)!.element, $('button'));
			const sideBarButton = append(views.get(Parts.SIDEBAR_PART)!.element, $('button'));
			const state = layout.getPartsLayoutState();

			auxiliaryBarButton.focus();
			layout.applyPartsLayoutState(state);
			const auxiliaryBarButtonKeptFocus = mainWindow.document.activeElement === auxiliaryBarButton;

			sideBarButton.focus();
			layout.applyPartsLayoutState({ ...state, sideBar: { ...state.sideBar, visible: false } });

			assert.deepStrictEqual({ auxiliaryBarButtonKeptFocus, focused: focus.focused }, { auxiliaryBarButtonKeptFocus: true, focused: ['editor'] });
		});

		test('content that an editor shows outside its element has the focus in the editor, which goes to the maximized part when the editor area hides', () => {
			const { layout, views, focus } = createStateLayout();
			mainWindow.document.body.appendChild(layout.mainContainer);
			store.add(toDisposable(() => layout.mainContainer.remove()));
			// As a notebook or a webview shows its content outside the editor's element, linked to an element of the editor by its id
			const outside = append(mainWindow.document.body, $('button'));
			store.add(toDisposable(() => outside.remove()));
			setParentFlowTo(outside, append(views.get(Parts.EDITOR_PART)!.element, $('div#layout-test-editor-content')));
			const state = layout.getPartsLayoutState();

			outside.focus();
			layout.applyPartsLayoutState({ ...state, auxiliaryBar: { ...state.auxiliaryBar, maximized: true } });

			assert.deepStrictEqual(focus.focused, ['auxiliarybar']);
		});

		test('a secondary side bar maximized over a maximized panel, restored and then the panel, gives the parts their widths from before', () => {
			const widths = (layout: Layout, views: Map<Parts, Part>) => [Parts.SIDEBAR_PART, Parts.EDITOR_PART, Parts.PANEL_PART, Parts.AUXILIARYBAR_PART]
				.map(part => `${part.split('.').pop()} ${currentGrid(layout).getViewSize(views.get(part)!).width}x${currentGrid(layout).getViewSize(views.get(part)!).height}`);
			const before: Record<string, string[]> = {};
			const restored: Record<string, string[]> = {};
			for (const panel of [Position.BOTTOM, Position.LEFT, Position.RIGHT]) {
				const maximized = createStateLayout(undefined, { ...configuration, panel });
				before[panel] = widths(maximized.layout, maximized.views);
				maximized.layout.toggleMaximizedPanel();
				maximized.layout.toggleMaximizedAuxiliaryBar();

				const { layout, views } = createStateLayout(undefined, { ...configuration, panel });
				layout.applyPartsLayoutState(maximized.layout.getPartsLayoutState());
				layout.toggleMaximizedAuxiliaryBar();
				layout.toggleMaximizedPanel();
				restored[panel] = widths(layout, views);
			}

			assert.deepStrictEqual(restored, before);
		});

		test('a window that starts with the secondary side bar maximized over a maximized panel on the left or right gives the parts their widths from before', () => {
			const widths = (layout: Layout, views: Map<Parts, Part>) => [Parts.SIDEBAR_PART, Parts.EDITOR_PART, Parts.PANEL_PART, Parts.AUXILIARYBAR_PART]
				.map(part => `${part.split('.').pop()} ${currentGrid(layout).getViewSize(views.get(part)!).width}`);
			const before: Record<string, string[]> = {};
			const restored: Record<string, string[]> = {};
			for (const panel of [Position.LEFT, Position.RIGHT]) {
				{
					const layoutConfiguration = { ...configuration, panel };
					const key = `${panel}`;
					const maximized = createStateLayout(undefined, layoutConfiguration);
					before[key] = widths(maximized.layout, maximized.views);
					maximized.layout.toggleMaximizedPanel();
					maximized.layout.toggleMaximizedAuxiliaryBar();
					// The sizes as the layout saves them as the window closes (see `createWorkbenchLayout`)
					const grid = currentGrid(maximized.layout);
					const initialization = new Map<string, unknown>([
						['sideBar.size', grid.getViewCachedVisibleSize(maximized.views.get(Parts.SIDEBAR_PART)!)],
						['panel.size', grid.getViewCachedVisibleSize(maximized.views.get(Parts.PANEL_PART)!)],
						['auxiliaryBar.size', grid.getViewSize(maximized.views.get(Parts.AUXILIARYBAR_PART)!).width],
					]);

					const { layout, views } = createStateLayout({ ...maximized.save(), initialization }, layoutConfiguration);
					layout.toggleMaximizedAuxiliaryBar();
					layout.toggleMaximizedPanel();
					restored[key] = widths(layout, views);
				}
			}

			assert.deepStrictEqual(restored, before);
		});

		test('a banner that shows keeps showing', () => {
			const { layout, views } = createStateLayout();
			layout.setPartHidden(false, Parts.BANNER_PART);

			layout.applyPartsLayoutState(layout.getPartsLayoutState());

			assert.strictEqual(currentGrid(layout).isViewVisible(views.get(Parts.BANNER_PART)!), true);
		});

		test('a state that applies before the grid exists changes nothing, and reports an error', () => {
			const errors: unknown[] = [];
			const previousHandler = errorHandler.getUnexpectedErrorHandler();
			setUnexpectedErrorHandler(error => errors.push(error));
			store.add(toDisposable(() => setUnexpectedErrorHandler(previousHandler)));
			const createGridDescriptor = (layout: Layout) => (Reflect.get(layout, 'createGridDescriptor') as () => ISerializedGrid).call(layout);
			const { layout, descriptor } = createLayout(configuration);
			const state = layout.getPartsLayoutState();

			layout.applyPartsLayoutState({ ...state, panel: { ...state.panel, maximized: true } });

			assert.deepStrictEqual({ descriptor: createGridDescriptor(layout), errors: errors.length }, { descriptor, errors: 1 });
		});

		test('a view container that opens once the extensions register does not show its part when another state hid it meanwhile', async () => {
			const open = async (hideMeanwhile: boolean) => {
				const { layout } = createStateLayout();
				const registered = new DeferredPromise<void>();
				let isRegistered = false;
				let active: string | undefined;
				const opened: string[] = [];
				Object.assign(layout, {
					extensionService: { whenInstalledExtensionsRegistered: () => registered.p },
					paneCompositeService: {
						onDidPaneCompositeOpen: Event.None,
						onDidPaneCompositeClose: Event.None,
						getActivePaneComposite: () => active ? { getId: () => active } : undefined,
						getLastActivePaneCompositeId: (location: ViewContainerLocation) => location === ViewContainerLocation.Sidebar ? 'extensionViewContainer' : undefined,
						getPaneComposite: () => isRegistered ? {} : undefined,
						hideActivePaneComposite: () => active = undefined,
						// As a part opens a view container: once it is registered, showing the part when it is hidden
						openPaneComposite: async (id: string | undefined) => {
							if (!isRegistered) {
								await registered.p;
							}
							if (!id) {
								return undefined;
							}
							opened.push(id);
							active = id;
							if (!layout.isVisible(Parts.SIDEBAR_PART)) {
								layout.setPartHidden(false, Parts.SIDEBAR_PART);
							}
							return {};
						},
					},
				});
				const state = layout.getPartsLayoutState();

				layout.applyPartsLayoutState(state);
				if (hideMeanwhile) {
					layout.applyPartsLayoutState({ ...state, sideBar: { ...state.sideBar, visible: false } });
				}
				isRegistered = true;
				registered.complete();
				await timeout(0);

				return { sideBarVisible: layout.isVisible(Parts.SIDEBAR_PART), opened };
			};

			assert.deepStrictEqual({ hiddenMeanwhile: await open(true), shownMeanwhile: await open(false) }, {
				hiddenMeanwhile: { sideBarVisible: false, opened: [] },
				shownMeanwhile: { sideBarVisible: true, opened: ['extensionViewContainer'] },
			});
		});

		test('a panel whose view container that was active last is an extension\'s shows it once the extensions register, rather than another or none', async () => {
			const open = async (builtInViewContainers: string[]) => {
				const { layout } = createStateLayout();
				const registered = new DeferredPromise<boolean>();
				const viewContainers = new Set(builtInViewContainers);
				const opened: string[] = [];
				Object.assign(layout, {
					extensionService: { whenInstalledExtensionsRegistered: () => registered.p },
					paneCompositeService: {
						onDidPaneCompositeOpen: Event.None,
						onDidPaneCompositeClose: Event.None,
						getActivePaneComposite: () => undefined,
						getLastActivePaneCompositeId: (location: ViewContainerLocation) => location === ViewContainerLocation.Panel ? 'extensionViewContainer' : undefined,
						getPaneComposite: (id: string) => viewContainers.has(id) ? {} : undefined,
						getVisiblePaneCompositeIds: () => [],
						openPaneComposite: async (id: string | undefined) => {
							if (id) {
								opened.push(id);
							}
							return id ? {} : undefined;
						},
					},
				});
				// Until the extensions register, the view container of an extension is not there, and so has no views
				Object.assign(Reflect.get(layout, 'viewDescriptorService'), {
					getViewContainersByLocation: (location: ViewContainerLocation) => location === ViewContainerLocation.Panel ? [...viewContainers].map(id => ({ id })) : [],
					getViewContainerById: (id: string) => viewContainers.has(id) ? { id } : null,
					getViewContainerModel: () => ({ activeViewDescriptors: [{}] }),
					getDefaultViewContainer: () => undefined,
				});

				layout.applyPartsLayoutState(layout.getPartsLayoutState());
				const beforeRegistration = [...opened];
				viewContainers.add('extensionViewContainer');
				registered.complete(true);
				await timeout(0);

				return { beforeRegistration, opened };
			};

			assert.deepStrictEqual({ besideBuiltIn: await open(['workbench.panel.markers']), alone: await open([]) }, {
				besideBuiltIn: { beforeRegistration: [], opened: ['extensionViewContainer'] },
				alone: { beforeRegistration: [], opened: ['extensionViewContainer'] },
			});
		});

		test('the focus that goes to a maximized secondary side bar, as the editor area that had it hides, goes to the view container that opens there once the extensions register, unless something has the focus by then', async () => {
			const apply = async (focusMeanwhile: boolean) => {
				const { layout, views } = createStateLayout();
				mainWindow.document.body.appendChild(layout.mainContainer);
				store.add(toDisposable(() => layout.mainContainer.remove()));
				const editorButton = append(views.get(Parts.EDITOR_PART)!.element, $('button'));
				const viewContainerButton = append(views.get(Parts.AUXILIARYBAR_PART)!.element, $('button'));
				const statusBarButton = append(views.get(Parts.STATUSBAR_PART)!.element, $('button'));
				const registered = new DeferredPromise<boolean>();
				const viewContainers = new Set<string>();
				let active: string | undefined;
				Object.assign(layout, {
					extensionService: { whenInstalledExtensionsRegistered: () => registered.p },
					paneCompositeService: {
						onDidPaneCompositeOpen: Event.None,
						onDidPaneCompositeClose: Event.None,
						getActivePaneComposite: (location: ViewContainerLocation) => location === ViewContainerLocation.AuxiliaryBar && active ? { getId: () => active } : undefined,
						getLastActivePaneCompositeId: (location: ViewContainerLocation) => location === ViewContainerLocation.AuxiliaryBar ? 'extensionViewContainer' : undefined,
						getPaneComposite: (id: string) => viewContainers.has(id) ? {} : undefined,
						getVisiblePaneCompositeIds: () => [],
						openPaneComposite: async (id: string | undefined) => {
							active = id;
							return id ? {} : undefined;
						},
					},
					// As focusing the secondary side bar focuses its active view container, if it has one
					focusPart: (part: Parts) => {
						if (part === Parts.AUXILIARYBAR_PART && active) {
							viewContainerButton.focus();
						}
					},
				});
				// Until the extensions register, the view container of an extension is not there, and so has no views
				Object.assign(Reflect.get(layout, 'viewDescriptorService'), {
					getViewContainersByLocation: (location: ViewContainerLocation) => location === ViewContainerLocation.AuxiliaryBar ? [...viewContainers].map(id => ({ id })) : [],
					getViewContainerById: (id: string) => viewContainers.has(id) ? { id } : null,
					getViewContainerModel: () => ({ activeViewDescriptors: [{}] }),
					getDefaultViewContainer: () => undefined,
				});
				const state = layout.getPartsLayoutState();

				editorButton.focus();
				layout.applyPartsLayoutState({ ...state, auxiliaryBar: { ...state.auxiliaryBar, maximized: true } });
				if (focusMeanwhile) {
					statusBarButton.focus();
				}
				viewContainers.add('extensionViewContainer');
				registered.complete(true);
				await timeout(0);

				const activeElement = mainWindow.document.activeElement;
				return { opened: active, focused: activeElement === viewContainerButton ? 'view container' : activeElement === statusBarButton ? 'status bar' : activeElement?.tagName.toLowerCase() };
			};

			assert.deepStrictEqual({ focusLost: await apply(false), focusedMeanwhile: await apply(true) }, {
				focusLost: { opened: 'extensionViewContainer', focused: 'view container' },
				focusedMeanwhile: { opened: 'extensionViewContainer', focused: 'status bar' },
			});
		});

		test('describes the view container that each part shows, or that it showed last while it shows none', () => {
			const { layout } = createStateLayout();
			Object.assign(layout, {
				paneCompositeService: {
					getActivePaneComposite: (location: ViewContainerLocation) => location === ViewContainerLocation.Sidebar ? { getId: () => 'workbench.view.explorer' } : undefined,
					getLastActivePaneCompositeId: (location: ViewContainerLocation) => location === ViewContainerLocation.Sidebar ? 'workbench.view.search' : location === ViewContainerLocation.Panel ? 'terminal' : '',
				},
			});
			const state = layout.getPartsLayoutState();

			assert.deepStrictEqual([state.sideBar.viewContainerId, state.panel.viewContainerId, state.auxiliaryBar.viewContainerId], ['workbench.view.explorer', 'terminal', undefined]);
		});

		/**
		 * A layout whose side bar shows Explorer, with the view containers of the side bar opening and closing as they do in the
		 * real layout. The view container of an extension is there once the extensions register.
		 */
		function createViewContainersLayout() {
			const created = createStateLayout();
			const { layout, views } = created;
			mainWindow.document.body.appendChild(layout.mainContainer);
			store.add(toDisposable(() => layout.mainContainer.remove()));
			const explorerButton = append(views.get(Parts.SIDEBAR_PART)!.element, $('button'));
			const statusBarButton = append(views.get(Parts.STATUSBAR_PART)!.element, $('button'));
			const registered = new DeferredPromise<boolean>();
			const viewContainers = new Set(['workbench.view.explorer', 'workbench.view.search']);
			const onDidOpen = store.add(new Emitter<{ viewContainerLocation: ViewContainerLocation }>());
			const onDidClose = store.add(new Emitter<{ viewContainerLocation: ViewContainerLocation }>());
			const sideBar = { active: 'workbench.view.explorer' as string | undefined, opened: [] as string[] };
			// What has the focus in a view container hides with it
			const show = (id: string | undefined) => {
				if (sideBar.active) {
					onDidClose.fire({ viewContainerLocation: ViewContainerLocation.Sidebar });
				}
				sideBar.active = id;
				explorerButton.style.display = id === 'workbench.view.explorer' ? '' : 'none';
				if (id) {
					onDidOpen.fire({ viewContainerLocation: ViewContainerLocation.Sidebar });
				}
			};
			Object.assign(layout, {
				extensionService: { whenInstalledExtensionsRegistered: () => registered.p },
				paneCompositeService: {
					onDidPaneCompositeOpen: onDidOpen.event,
					onDidPaneCompositeClose: onDidClose.event,
					getActivePaneComposite: (location: ViewContainerLocation) => location === ViewContainerLocation.Sidebar && sideBar.active ? { getId: () => sideBar.active } : undefined,
					getLastActivePaneCompositeId: (location: ViewContainerLocation) => location === ViewContainerLocation.Sidebar ? 'workbench.view.explorer' : undefined,
					getPaneComposite: (id: string, location: ViewContainerLocation) => location === ViewContainerLocation.Sidebar && viewContainers.has(id) ? {} : undefined,
					hideActivePaneComposite: () => show(undefined),
					// As a part opens a view container: one that is not there yet waits for the extensions to register
					openPaneComposite: async (id: string | undefined, _location: ViewContainerLocation, focus?: boolean) => {
						if (id && !viewContainers.has(id)) {
							await registered.p;
						}
						if (!id || !viewContainers.has(id)) {
							return undefined;
						}
						sideBar.opened.push(focus ? `${id} with focus` : id);
						show(id);
						return {};
					},
				},
			});
			const register = async () => {
				viewContainers.add('extensionViewContainer');
				registered.complete(true);
				await timeout(0);
			};
			const sideBarState = (viewContainerId: string): IPartsLayoutState => {
				const state = layout.getPartsLayoutState();
				return { ...state, sideBar: { ...state.sideBar, viewContainerId } };
			};
			return { ...created, explorerButton, statusBarButton, sideBar, show, register, sideBarState };
		}

		test('a part that shows another view container opens the one of the state, without focus, and keeps the focus that was in the one it showed, also when it opens once the extensions register, unless the focus moved elsewhere meanwhile', async () => {
			const apply = async (viewContainerId: string, moveFocusMeanwhile: boolean) => {
				const { layout, focus, explorerButton, statusBarButton, sideBar, register, sideBarState } = createViewContainersLayout();
				const state = sideBarState(viewContainerId);

				explorerButton.focus();
				layout.applyPartsLayoutState(state);
				layout.applyPartsLayoutState(state);
				if (moveFocusMeanwhile) {
					statusBarButton.focus();
				}
				await register();

				return { opened: sideBar.opened, focused: focus.focused, statusBarFocused: mainWindow.document.activeElement === statusBarButton };
			};

			assert.deepStrictEqual({
				registered: await apply('workbench.view.search', false),
				onceRegistered: await apply('extensionViewContainer', false),
				focusMovedMeanwhile: await apply('extensionViewContainer', true),
			}, {
				registered: { opened: ['workbench.view.search'], focused: ['sidebar'], statusBarFocused: false },
				onceRegistered: { opened: ['extensionViewContainer'], focused: ['sidebar'], statusBarFocused: false },
				focusMovedMeanwhile: { opened: ['extensionViewContainer'], focused: [], statusBarFocused: true },
			});
		});

		test('a part opens the view container of the state that an extension contributes once the extensions register, unless what the part shows changed meanwhile, also back to what it showed, and keeps the one it shows when the state\'s is not there', async () => {
			const apply = async (viewContainerId: string, meanwhile?: 'switchBack' | 'hideAndShow') => {
				const { layout, sideBar, show, register, sideBarState } = createViewContainersLayout();

				layout.applyPartsLayoutState(sideBarState(viewContainerId));
				if (meanwhile === 'switchBack') {
					show('workbench.view.search');
					show('workbench.view.explorer');
				} else if (meanwhile === 'hideAndShow') {
					layout.setPartHidden(true, Parts.SIDEBAR_PART);
					layout.setPartHidden(false, Parts.SIDEBAR_PART);
				}
				await register();

				return { active: sideBar.active, sideBarVisible: layout.isVisible(Parts.SIDEBAR_PART) };
			};

			assert.deepStrictEqual({
				registers: await apply('extensionViewContainer'),
				switchedBackMeanwhile: await apply('extensionViewContainer', 'switchBack'),
				hiddenAndShownMeanwhile: await apply('extensionViewContainer', 'hideAndShow'),
				notThere: await apply('uninstalledViewContainer'),
			}, {
				registers: { active: 'extensionViewContainer', sideBarVisible: true },
				switchedBackMeanwhile: { active: 'workbench.view.explorer', sideBarVisible: true },
				hiddenAndShownMeanwhile: { active: 'workbench.view.explorer', sideBarVisible: true },
				notThere: { active: 'workbench.view.explorer', sideBarVisible: true },
			});
		});

		test('a part does not restore its view container of an extension, which opens once the extensions register as the window starts, when a state applied meanwhile', async () => {
			const restore = async (applyMeanwhile: boolean) => {
				const { layout, sideBar, register, sideBarState } = createViewContainersLayout();

				const restored = (Reflect.get(layout, 'restoreViewContainer') as (location: ViewContainerLocation, id: string) => Promise<void>).call(layout, ViewContainerLocation.Sidebar, 'extensionViewContainer');
				if (applyMeanwhile) {
					layout.applyPartsLayoutState(sideBarState('workbench.view.search'));
				}
				await register();
				await restored;

				return sideBar.active;
			};

			assert.deepStrictEqual({ stateApplied: await restore(true), noState: await restore(false) }, { stateApplied: 'workbench.view.search', noState: 'extensionViewContainer' });
		});
	});
});
