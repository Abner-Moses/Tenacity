//! `userDataProfiles` channel. Port of the main-process `UserDataProfilesService` as the window sees it
//! (`platform/userDataProfile/common/userDataProfileIpc.ts`). Only the default profile exists.

use futures::future::{BoxFuture, FutureExt, ready};
use futures::stream::StreamExt;
use vscode_ipc::{CallError, EventStream, ServerChannel, Value};

pub struct Channel {
	/// The default profile, as `IUserDataProfile` JSON (`window_config.rs`).
	default_profile: serde_json::Value,
}

impl Channel {
	pub fn new(default_profile: serde_json::Value) -> Self {
		Self { default_profile }
	}

	fn handle(&self, command: &str, arg: serde_json::Value) -> Result<serde_json::Value, CallError> {
		let missing = || CallError::message(format!("Profile '{}' does not exist", arg[0]["name"].as_str().unwrap_or_default()));
		match command {
			// shortcut: only the default profile exists (no profiles UI, no profile storage), so
			// creating one fails; port the profile store (state.vscdb `userDataProfiles`) to enable it.
			"createProfile" | "createNamedProfile" | "createTransientProfile" => {
				Err(CallError::message("Creating profiles is not supported: only the default profile exists"))
			}
			// Same checks and messages as upstream for the profiles that can exist here.
			"removeProfile" if arg[0]["isDefault"] == true => Err(CallError::message("Cannot remove default profile")),
			"removeProfile" => Err(missing()),
			// Upstream leaves the default profile untouched and returns it.
			"updateProfile" if arg[0]["id"] == self.default_profile["id"] => Ok(self.default_profile.clone()),
			"updateProfile" => Err(missing()),
			// With only the default profile there are no associations to change, no workspaces to
			// reset, no transient profiles and no profile folders to clean up.
			"setProfileForWorkspace" | "resetWorkspaces" | "cleanUp" | "cleanUpTransientProfiles" => Ok(serde_json::Value::Null),
			_ => Err(CallError::message(format!("Invalid call {command}"))),
		}
	}
}

impl ServerChannel for Channel {
	fn call(&self, _ctx: &str, command: &str, arg: Value) -> BoxFuture<'static, Result<Value, CallError>> {
		ready(self.handle(command, arg.into_json()).map(Value::from_json)).boxed()
	}

	fn listen(&self, _ctx: &str, event: &str, _arg: Value) -> Result<EventStream, CallError> {
		match event {
			// Never fire: the profile list can't change and workspaces can't be reset (see above).
			"onDidChangeProfiles" | "onDidResetWorkspaces" => Ok(futures::stream::pending().boxed()),
			_ => Err(CallError::message(format!("Invalid listen {event}"))),
		}
	}
}

#[cfg(test)]
mod tests {
	use super::*;
	use serde_json::json;

	fn channel() -> Channel {
		Channel::new(json!({ "id": "__default__profile__", "name": "Default", "isDefault": true }))
	}

	#[test]
	fn default_profile_is_kept_and_cannot_be_removed() {
		let c = channel();
		let default = c.default_profile.clone();
		assert_eq!(c.handle("updateProfile", json!([default, {}])).unwrap(), default);
		assert!(matches!(c.handle("removeProfile", json!([default])), Err(CallError::Error(e)) if e.message == "Cannot remove default profile"));
	}

	#[test]
	fn housekeeping_succeeds_and_creation_fails() {
		let c = channel();
		assert!(c.handle("cleanUp", json!([])).is_ok());
		assert!(c.handle("createNamedProfile", json!(["x"])).is_err());
		assert!(c.handle("bogus", json!([])).is_err());
	}
}
