//! Request/response framing (`RequestType` / `ResponseType` in ipc.ts).
//!
//! A message is `serialize(header) ++ serialize(body)`:
//!
//! | message        | header                              | body           |
//! |----------------|-------------------------------------|----------------|
//! | Promise        | `[100, id, channelName, name]`      | argument       |
//! | PromiseCancel  | `[101, id]`                         | undefined      |
//! | EventListen    | `[102, id, channelName, name]`      | argument       |
//! | EventDispose   | `[103, id]`                         | undefined      |
//! | Initialize     | `[200]`                             | undefined      |
//! | PromiseSuccess | `[201, id]`                         | result         |
//! | PromiseError   | `[202, id]`                         | `{message, name, stack: string[]?}` |
//! | PromiseErrorObj| `[203, id]`                         | thrown non-Error value |
//! | EventFire      | `[204, id]`                         | event payload  |

use serde_json::json;

use crate::value::{DecodeError, Reader, Value};

#[derive(Debug, Clone, PartialEq)]
pub enum Request {
	Promise { id: i32, channel: String, name: String, arg: Value },
	PromiseCancel { id: i32 },
	EventListen { id: i32, channel: String, name: String, arg: Value },
	EventDispose { id: i32 },
}

/// What the TS client turns back into an `Error` (`name` is preserved, e.g. file-system
/// error codes like `EntryNotFound (FileSystemError)` travel in `name`).
#[derive(Debug, Clone, PartialEq)]
pub struct ErrorData {
	pub message: String,
	pub name: String,
	pub stack: Option<Vec<String>>,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Response {
	Initialize,
	PromiseSuccess { id: i32, data: Value },
	PromiseError { id: i32, error: ErrorData },
	PromiseErrorObj { id: i32, data: Value },
	EventFire { id: i32, data: Value },
}

fn frame(header: Value, body: Value) -> Vec<u8> {
	let mut out = Vec::new();
	header.encode(&mut out);
	body.encode(&mut out);
	out
}

fn int(i: i32) -> Value {
	Value::Int(i)
}

fn bad(what: &'static str) -> DecodeError {
	DecodeError::Header(what)
}

/// Reads `header[index]` as an int.
fn header_int(header: &[Value], index: usize) -> Result<i32, DecodeError> {
	header.get(index).and_then(Value::as_int).ok_or_else(|| bad("expected int"))
}

fn header_str(header: &[Value], index: usize) -> Result<String, DecodeError> {
	header.get(index).and_then(Value::as_str).map(str::to_owned).ok_or_else(|| bad("expected string"))
}

fn split(bytes: &[u8]) -> Result<(Vec<Value>, Value), DecodeError> {
	let mut reader = Reader::new(bytes);
	let header = match Value::decode(&mut reader)? {
		Value::Array(items) => items,
		_ => return Err(bad("header is not an array")),
	};
	let body = Value::decode(&mut reader)?;
	Ok((header, body))
}

impl Request {
	pub fn encode(&self) -> Vec<u8> {
		match self {
			Request::Promise { id, channel, name, arg } => frame(
				Value::Array(vec![int(100), int(*id), Value::String(channel.clone()), Value::String(name.clone())]),
				arg.clone(),
			),
			Request::PromiseCancel { id } => frame(Value::Array(vec![int(101), int(*id)]), Value::Undefined),
			Request::EventListen { id, channel, name, arg } => frame(
				Value::Array(vec![int(102), int(*id), Value::String(channel.clone()), Value::String(name.clone())]),
				arg.clone(),
			),
			Request::EventDispose { id } => frame(Value::Array(vec![int(103), int(*id)]), Value::Undefined),
		}
	}

	pub fn decode(bytes: &[u8]) -> Result<Request, DecodeError> {
		let (h, body) = split(bytes)?;
		Self::from_parts(h, body)
	}

	pub(crate) fn from_parts(h: Vec<Value>, body: Value) -> Result<Request, DecodeError> {
		Ok(match header_int(&h, 0)? {
			100 => Request::Promise { id: header_int(&h, 1)?, channel: header_str(&h, 2)?, name: header_str(&h, 3)?, arg: body },
			101 => Request::PromiseCancel { id: header_int(&h, 1)? },
			102 => Request::EventListen { id: header_int(&h, 1)?, channel: header_str(&h, 2)?, name: header_str(&h, 3)?, arg: body },
			103 => Request::EventDispose { id: header_int(&h, 1)? },
			_ => return Err(bad("unknown request type")),
		})
	}
}

impl Response {
	pub fn encode(&self) -> Vec<u8> {
		match self {
			Response::Initialize => frame(Value::Array(vec![int(200)]), Value::Undefined),
			Response::PromiseSuccess { id, data } => frame(Value::Array(vec![int(201), int(*id)]), data.clone()),
			Response::PromiseError { id, error } => {
				// Upstream sends `stack: undefined`, which JSON.stringify leaves out.
				let mut body = json!({ "message": error.message, "name": error.name });
				if let Some(stack) = &error.stack {
					body["stack"] = json!(stack);
				}
				frame(Value::Array(vec![int(202), int(*id)]), Value::Object(body))
			}
			Response::PromiseErrorObj { id, data } => frame(Value::Array(vec![int(203), int(*id)]), data.clone()),
			Response::EventFire { id, data } => frame(Value::Array(vec![int(204), int(*id)]), data.clone()),
		}
	}

	pub fn decode(bytes: &[u8]) -> Result<Response, DecodeError> {
		let (h, body) = split(bytes)?;
		Self::from_parts(h, body)
	}

	pub(crate) fn from_parts(h: Vec<Value>, body: Value) -> Result<Response, DecodeError> {
		Ok(match header_int(&h, 0)? {
			200 => Response::Initialize,
			201 => Response::PromiseSuccess { id: header_int(&h, 1)?, data: body },
			202 => {
				let obj = body.into_json();
				Response::PromiseError {
					id: header_int(&h, 1)?,
					error: ErrorData {
						message: obj["message"].as_str().unwrap_or_default().to_owned(),
						name: obj["name"].as_str().unwrap_or_default().to_owned(),
						stack: obj["stack"].as_array().map(|a| a.iter().filter_map(|s| s.as_str().map(str::to_owned)).collect()),
					},
				}
			}
			203 => Response::PromiseErrorObj { id: header_int(&h, 1)?, data: body },
			204 => Response::EventFire { id: header_int(&h, 1)?, data: body },
			_ => return Err(bad("unknown response type")),
		})
	}
}

#[cfg(test)]
mod tests {
	use super::*;

	#[test]
	fn requests_roundtrip() {
		for r in [
			Request::Promise { id: 1, channel: "storage".into(), name: "getItems".into(), arg: Value::Object(json!({"workspace": null})) },
			Request::PromiseCancel { id: 1 },
			Request::EventListen { id: 2, channel: "nativeHost".into(), name: "onDidFocusMainWindow".into(), arg: Value::Undefined },
			Request::EventDispose { id: 2 },
		] {
			assert_eq!(Request::decode(&r.encode()).unwrap(), r);
		}
	}

	#[test]
	fn responses_roundtrip() {
		let err = ErrorData { message: "nope".into(), name: "EntryNotFound (FileSystemError)".into(), stack: Some(vec!["at x".into()]) };
		for r in [
			Response::Initialize,
			Response::PromiseSuccess { id: 7, data: Value::VSBuffer(b"abc".to_vec()) },
			Response::PromiseError { id: 7, error: err },
			Response::PromiseErrorObj { id: 7, data: Value::String("plain".into()) },
			Response::EventFire { id: 3, data: Value::Int(42) },
		] {
			assert_eq!(Response::decode(&r.encode()).unwrap(), r);
		}
	}

	#[test]
	fn error_without_stack_leaves_it_out() {
		let r = Response::PromiseError { id: 1, error: ErrorData { message: "m".into(), name: "N".into(), stack: None } };
		let (_, body) = split(&r.encode()).unwrap();
		assert_eq!(body, Value::Object(json!({"message": "m", "name": "N"})));
		assert_eq!(Response::decode(&[4, 0, 0]), Err(DecodeError::Header("expected int")));
	}

	#[test]
	fn initialize_is_the_exact_ts_bytes() {
		// serialize([200]) = Array(1) Int(200) ; serialize(undefined)
		assert_eq!(Response::Initialize.encode(), [4, 1, 6, 0xc8, 0x01, 0]);
	}
}
