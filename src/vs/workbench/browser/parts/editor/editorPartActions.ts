/*---------------------------------------------------------------------------------------------
 *  Copyright (c) Microsoft Corporation. All rights reserved.
 *  Licensed under the MIT License. See License.txt in the project root for license information.
 *--------------------------------------------------------------------------------------------*/

import { isHTMLElement } from '../../../../base/browser/dom.js';
import { localize } from '../../../../nls.js';
import { EditorsOrder } from '../../../common/editor.js';
import { IEditorPart } from '../../../services/editor/common/editorGroupsService.js';

/**
 * The name of a part: the accessible name of its region, else the names of
 * its editors.
 */
export function getPartName(part: IEditorPart): string {
	const element = (part as { element?: unknown }).element;
	const label = isHTMLElement(element) ? element.getAttribute('aria-label') : null;

	return label || getPartEditorNames(part) || localize('part', "Part");
}

function getPartEditorNames(part: IEditorPart): string {
	return part.groups.flatMap(group => group.getEditors(EditorsOrder.SEQUENTIAL).map(editor => editor.getName())).join(', ');
}
