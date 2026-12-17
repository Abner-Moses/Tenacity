//! `encryption` channel. Port of `EncryptionMainService` (`platform/encryption/electron-main`):
//! `secretStorage` encrypts extension secrets with it. Upstream uses Electron `safeStorage`; here a
//! random 256-bit key lives in the macOS Keychain and values are sealed with AES-256-GCM.
// shortcut: macOS only, the key store is the Keychain (security-framework).

use std::sync::{Arc, OnceLock};

use aes_gcm::aead::{Aead, KeyInit};
use aes_gcm::{Aes256Gcm, Nonce};
use base64::Engine;
use base64::engine::general_purpose::STANDARD;
use futures::future::{BoxFuture, FutureExt};
use security_framework::passwords::{get_generic_password, set_generic_password};
use security_framework::random::SecRandom;
use vscode_ipc::{CallError, EventStream, ServerChannel, Value};

const SERVICE: &str = "Tenacity OSS Safe Storage";
const ACCOUNT: &str = "Tenacity OSS";
const PREFIX: &str = "v1:";
const NONCE_LEN: usize = 12;
const KEY_LEN: usize = 32;
// errSecItemNotFound
const NOT_FOUND: i32 = -25300;

fn random<const N: usize>() -> Result<[u8; N], String> {
	let mut bytes = [0u8; N];
	SecRandom::default().copy_bytes(&mut bytes).map_err(|e| format!("random: {e}"))?;
	Ok(bytes)
}

/// The only Keychain access: read the key, or create and store it when missing.
fn keychain_key() -> Result<[u8; KEY_LEN], String> {
	match get_generic_password(SERVICE, ACCOUNT) {
		Ok(bytes) => bytes.try_into().map_err(|_| "Keychain key has the wrong length".to_owned()),
		Err(e) if e.code() == NOT_FOUND => {
			let key = random::<KEY_LEN>()?;
			set_generic_password(SERVICE, ACCOUNT, &key).map_err(|e| format!("Keychain: {e}"))?;
			Ok(key)
		}
		Err(e) => Err(format!("Keychain: {e}")),
	}
}

fn encrypt(key: &[u8; KEY_LEN], value: &str) -> Result<String, String> {
	let nonce = random::<NONCE_LEN>()?;
	let sealed = Aes256Gcm::new(key.into()).encrypt(&Nonce::try_from(nonce.as_slice()).map_err(|_| "bad nonce".to_owned())?, value.as_bytes()).map_err(|_| "Encryption failed".to_owned())?;
	Ok(format!("{PREFIX}{}", STANDARD.encode([nonce.as_slice(), &sealed].concat())))
}

fn decrypt(key: &[u8; KEY_LEN], value: &str) -> Result<String, String> {
	let bad = || "Invalid encrypted value".to_owned();
	let raw = STANDARD.decode(value.strip_prefix(PREFIX).ok_or_else(bad)?).map_err(|_| bad())?;
	if raw.len() < NONCE_LEN {
		return Err(bad());
	}
	let (nonce, sealed) = raw.split_at(NONCE_LEN);
	let plain = Aes256Gcm::new(key.into()).decrypt(&Nonce::try_from(nonce).map_err(|_| bad())?, sealed).map_err(|_| "Decryption failed".to_owned())?;
	String::from_utf8(plain).map_err(|_| bad())
}

#[derive(Default)]
pub struct Channel {
	key: Arc<OnceLock<[u8; KEY_LEN]>>,
}

fn string_arg(arg: &serde_json::Value) -> Result<String, CallError> {
	arg[0].as_str().map(str::to_owned).ok_or_else(|| CallError::message("Expected a string argument"))
}

impl ServerChannel for Channel {
	fn call(&self, _ctx: &str, command: &str, arg: Value) -> BoxFuture<'static, Result<Value, CallError>> {
		let arg = arg.into_json();
		let cell = self.key.clone();
		let command = command.to_owned();
		async move {
			// Blocking (the Keychain may prompt): only called inside `spawn_blocking`.
			let key = move || -> Result<[u8; KEY_LEN], String> {
				if let Some(key) = cell.get() {
					return Ok(*key);
				}
				let key = keychain_key()?;
				Ok(*cell.get_or_init(|| key))
			};
			let blocking = |f: Box<dyn FnOnce() -> Result<String, String> + Send>| async move {
				tokio::task::spawn_blocking(f).await.map_err(|e| CallError::message(e.to_string()))?.map_err(CallError::message)
			};
			Ok(match command.as_str() {
				"encrypt" => {
					let value = string_arg(&arg)?;
					Value::String(blocking(Box::new(move || encrypt(&key()?, &value))).await?)
				}
				"decrypt" => {
					let value = string_arg(&arg)?;
					Value::String(blocking(Box::new(move || decrypt(&key()?, &value))).await?)
				}
				"isEncryptionAvailable" => Value::Object(tokio::task::spawn_blocking(move || key().is_ok()).await.unwrap_or(false).into()),
				"getKeyStorageProvider" => Value::String("keychain_access".into()),
				// Upstream throws this on macOS too.
				"setUsePlainTextEncryption" => return Err(CallError::message("Setting plain text encryption is not supported on macOS.")),
				_ => return Err(CallError::message(format!("Call not found: {command}"))),
			})
		}
		.boxed()
	}

	fn listen(&self, _ctx: &str, event: &str, _arg: Value) -> Result<EventStream, CallError> {
		Err(CallError::message(format!("Event not found: {event}")))
	}
}

#[cfg(test)]
mod tests {
	use super::*;

	const KEY: [u8; KEY_LEN] = [7; KEY_LEN];

	#[test]
	fn round_trip() {
		let sealed = encrypt(&KEY, "s3cret ✓").unwrap();
		assert!(sealed.starts_with("v1:"));
		assert_eq!(decrypt(&KEY, &sealed).unwrap(), "s3cret ✓");
		assert_ne!(sealed, encrypt(&KEY, "s3cret ✓").unwrap(), "nonce must be random");
	}

	#[test]
	fn rejects_tamper_version_and_wrong_key() {
		let sealed = encrypt(&KEY, "x").unwrap();
		let mut raw = STANDARD.decode(&sealed[3..]).unwrap();
		*raw.last_mut().unwrap() ^= 1;
		assert!(decrypt(&KEY, &format!("v1:{}", STANDARD.encode(raw))).is_err());
		assert!(decrypt(&KEY, &sealed.replace("v1:", "v2:")).is_err());
		assert!(decrypt(&[8; KEY_LEN], &sealed).is_err());
		assert!(decrypt(&KEY, "v1:AAAA").is_err());
		assert!(decrypt(&KEY, "garbage").is_err());
	}
}
