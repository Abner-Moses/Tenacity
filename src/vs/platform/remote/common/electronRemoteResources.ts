/*---------------------------------------------------------------------------------------------
 *  Copyright (c) Microsoft Corporation. All rights reserved.
 *  Licensed under the MIT License. See License.txt in the project root for license information.
 *--------------------------------------------------------------------------------------------*/


export const NODE_REMOTE_RESOURCE_IPC_METHOD_NAME = 'request';

export const NODE_REMOTE_RESOURCE_CHANNEL_NAME = 'remoteResourceHandler';

export type NodeRemoteResourceResponse = { body: /* base64 */ string; mimeType?: string; statusCode: number };
