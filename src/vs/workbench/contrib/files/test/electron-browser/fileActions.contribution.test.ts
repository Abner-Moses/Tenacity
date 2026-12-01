/*---------------------------------------------------------------------------------------------
 *  Copyright (c) Microsoft Corporation. All rights reserved.
 *  Licensed under the MIT License. See License.txt in the project root for license information.
 *--------------------------------------------------------------------------------------------*/

import { ensureNoDisposablesAreLeakedInTestSuite } from '../../../../../base/test/common/utils.js';
import { MenuId } from '../../../../../platform/actions/common/actions.js';
import '../../electron-browser/fileActions.contribution.js';

suite('Chat file reveal menus', () => {
	const store = ensureNoDisposablesAreLeakedInTestSuite();

	for (const menu of [MenuId.ChatAttachmentsContext, MenuId.ChatInlineResourceAnchorContext, MenuId.ChatInputResourceAttachmentContext, MenuId.ChatImageContext]) {
	}

	for (const menu of [MenuId.ChatAttachmentsContext, MenuId.ChatInlineResourceAnchorContext, MenuId.ChatInputResourceAttachmentContext]) {
	}
});
