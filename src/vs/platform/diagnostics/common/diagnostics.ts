/*---------------------------------------------------------------------------------------------
 *  Copyright (c) Microsoft Corporation. All rights reserved.
 *  Licensed under the MIT License. See License.txt in the project root for license information.
 *--------------------------------------------------------------------------------------------*/

import { createDecorator } from '../../instantiation/common/instantiation.js';
import { IWorkspace } from '../../workspace/common/workspace.js';

export const IDiagnosticsService = createDecorator<IDiagnosticsService>('diagnosticsService');

export interface IDiagnosticsService {
	readonly _serviceBrand: undefined;

	getWorkspaceFileExtensions(workspace: IWorkspace): Promise<{ extensions: string[] }>;
}
