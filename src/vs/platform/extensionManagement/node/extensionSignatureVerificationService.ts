/*---------------------------------------------------------------------------------------------
 *  Copyright (c) Microsoft Corporation. All rights reserved.
 *  Licensed under the MIT License. See License.txt in the project root for license information.
 *--------------------------------------------------------------------------------------------*/

import { createPublicKey, verify } from 'crypto';
import { promises } from 'fs';
import { getErrorMessage } from '../../../base/common/errors.js';
import { buffer } from '../../../base/node/zip.js';
import { TargetPlatform } from '../../extensions/common/extensions.js';
import { createDecorator } from '../../instantiation/common/instantiation.js';
import { ILogService } from '../../log/common/log.js';
import { ExtensionSignatureVerificationCode } from '../common/extensionManagement.js';

export const IExtensionSignatureVerificationService = createDecorator<IExtensionSignatureVerificationService>('IExtensionSignatureVerificationService');

export interface IExtensionSignatureVerificationResult {
	readonly code: ExtensionSignatureVerificationCode;
}

/**
 * A service for verifying signed extensions.
 */
export interface IExtensionSignatureVerificationService {
	readonly _serviceBrand: undefined;

	/**
	 * Verifies an extension file (.vsix) against a signature archive file.
	 * @param extensionId The extension identifier.
	 * @param version The extension version.
	 * @param vsixFilePath The extension file path.
	 * @param signatureArchiveFilePath The signature archive file path.
	 * @returns returns the verification result or undefined if the verification was not executed.
	 */
	verify(extensionId: string, version: string, vsixFilePath: string, signatureArchiveFilePath: string, clientTargetPlatform?: TargetPlatform): Promise<IExtensionSignatureVerificationResult | undefined>;
}

/**
 * Open VSX signs the whole .vsix with this Ed25519 key (https://open-vsx.org/api/-/public-key/14ccb407-4e79-41ed-be5a-6d608325c45a).
 * It is built in, not downloaded: a key served next to the package would prove nothing about the server.
 */
// shortcut: one fixed key, add the new one when Open VSX rotates it (installs then fail with SignatureIsInvalid)
const OPEN_VSX_PUBLIC_KEY = `-----BEGIN PUBLIC KEY-----
MCowBQYDK2VwAyEAje+vAaSS1zHV5WHCJSa5UXvxRo6+yerEU3IEmtuEuF4=
-----END PUBLIC KEY-----`;

export class ExtensionSignatureVerificationService implements IExtensionSignatureVerificationService {
	declare readonly _serviceBrand: undefined;

	constructor(
		@ILogService private readonly logService: ILogService,
	) { }

	public async verify(extensionId: string, version: string, vsixFilePath: string, signatureArchiveFilePath: string): Promise<IExtensionSignatureVerificationResult> {
		const code = await this.doVerify(vsixFilePath, signatureArchiveFilePath);
		this.logService.info(`Extension signature verification result for ${extensionId}@${version}: ${code}`);
		return { code };
	}

	private async doVerify(vsixFilePath: string, signatureArchiveFilePath: string): Promise<ExtensionSignatureVerificationCode> {
		let signature: Buffer;
		try {
			signature = await buffer(signatureArchiveFilePath, '.signature.sig');
		} catch (error) {
			this.logService.error('Could not read the extension signature', getErrorMessage(error));
			return ExtensionSignatureVerificationCode.SignatureIsMissing;
		}

		try {
			const vsix = await promises.readFile(vsixFilePath);
			const valid = await new Promise<boolean>((c, e) => verify(null, vsix, createPublicKey(this.publicKey), signature, (error, result) => error ? e(error) : c(result)));
			return valid ? ExtensionSignatureVerificationCode.Success : ExtensionSignatureVerificationCode.SignatureIsInvalid;
		} catch (error) {
			this.logService.error('Could not verify the extension signature', getErrorMessage(error));
			return ExtensionSignatureVerificationCode.UnknownError;
		}
	}

	protected get publicKey(): string { return OPEN_VSX_PUBLIC_KEY; }
}
