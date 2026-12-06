//! Value encoding used by VS Code IPC (`serialize`/`deserialize` in
//! `src/vs/base/parts/ipc/common/ipc.ts`).
//!
//! Wire format: one type byte, then a payload.
//!
//! | type | name      | payload                                             |
//! |------|-----------|-----------------------------------------------------|
//! | 0    | Undefined | none                                                |
//! | 1    | String    | VQL length + UTF-8 bytes                            |
//! | 2    | Buffer    | VQL length + bytes (a Node `Buffer` / `Uint8Array`) |
//! | 3    | VSBuffer  | VQL length + bytes                                  |
//! | 4    | Array     | VQL count + that many values                        |
//! | 5    | Object    | VQL length + UTF-8 JSON (`JSON.stringify`)          |
//! | 6    | Int       | VQL-encoded 32-bit integer                          |
//!
//! VQL = 7 bits per byte, least significant group first, high bit = "more follows". The TS
//! writer shifts with `>>>` (unsigned), so negative integers take 5 bytes and decode back to a
//! signed 32-bit value. We reproduce that exactly.

use thiserror::Error;

#[derive(Debug, Clone, PartialEq)]
pub enum Value {
	Undefined,
	String(String),
	/// A raw `Uint8Array` / Node `Buffer`.
	Buffer(Vec<u8>),
	/// A `VSBuffer`. Same bytes as `Buffer`, but the TS side revives it as a `VSBuffer`.
	VSBuffer(Vec<u8>),
	Array(Vec<Value>),
	/// Anything else (objects, booleans, `null`, non-integer numbers), sent as JSON.
	Object(serde_json::Value),
	Int(i32),
}

const UNDEFINED: u8 = 0;
const STRING: u8 = 1;
const BUFFER: u8 = 2;
const VSBUFFER: u8 = 3;
const ARRAY: u8 = 4;
const OBJECT: u8 = 5;
const INT: u8 = 6;

#[derive(Debug, Error, PartialEq)]
pub enum DecodeError {
	#[error("unexpected end of message")]
	Eof,
	#[error("unknown value type {0}")]
	UnknownType(u8),
	#[error("invalid UTF-8 in string")]
	Utf8,
	#[error("invalid JSON in object: {0}")]
	Json(String),
	#[error("arrays nested deeper than {MAX_DEPTH} levels")]
	TooDeep,
	#[error("malformed header: {0}")]
	Header(&'static str),
}

/// ipc.ts frames nest 2-3 levels; the limit keeps a crafted frame from overflowing the stack.
const MAX_DEPTH: u32 = 64;

impl Value {
	/// Converts a JSON value the way the TS `serialize` would classify the equivalent JS value:
	/// strings → `String`, 32-bit integers → `Int`, arrays → `Array` (each element classified
	/// again), everything else → `Object`. Use it to build replies from `serde_json` data.
	pub fn from_json(v: serde_json::Value) -> Value {
		match v {
			serde_json::Value::String(s) => Value::String(s),
			serde_json::Value::Array(items) => Value::Array(items.into_iter().map(Value::from_json).collect()),
			serde_json::Value::Number(ref n) => match n.as_i64() {
				Some(i) if i32::try_from(i).is_ok() => Value::Int(i as i32),
				_ => Value::Object(v),
			},
			other => Value::Object(other),
		}
	}

	/// The inverse of [`Value::from_json`]. Buffers become arrays of byte numbers (what
	/// `JSON.stringify` does to a `Uint8Array`-like object is different, but Rust services never
	/// need that; use the variants directly when bytes matter). `Undefined` becomes `null`.
	pub fn into_json(self) -> serde_json::Value {
		match self {
			Value::Undefined => serde_json::Value::Null,
			Value::String(s) => serde_json::Value::String(s),
			Value::Buffer(b) | Value::VSBuffer(b) => serde_json::Value::Array(b.into_iter().map(|x| x.into()).collect()),
			Value::Array(items) => serde_json::Value::Array(items.into_iter().map(Value::into_json).collect()),
			Value::Object(v) => v,
			Value::Int(i) => i.into(),
		}
	}

	pub fn as_str(&self) -> Option<&str> {
		match self {
			Value::String(s) => Some(s),
			_ => None,
		}
	}

	pub fn as_int(&self) -> Option<i32> {
		match self {
			Value::Int(i) => Some(*i),
			_ => None,
		}
	}

	pub fn encode(&self, out: &mut Vec<u8>) {
		match self {
			Value::Undefined => out.push(UNDEFINED),
			Value::String(s) => write_bytes(out, STRING, s.as_bytes()),
			Value::Buffer(b) => write_bytes(out, BUFFER, b),
			Value::VSBuffer(b) => write_bytes(out, VSBUFFER, b),
			Value::Array(items) => {
				out.push(ARRAY);
				write_vql(out, items.len() as u32);
				for item in items {
					item.encode(out);
				}
			}
			Value::Object(v) => {
				// `serde_json::to_string` cannot fail for a `serde_json::Value`.
				let json = serde_json::to_string(v).expect("JSON value serializes");
				write_bytes(out, OBJECT, json.as_bytes());
			}
			Value::Int(i) => {
				out.push(INT);
				write_vql(out, *i as u32);
			}
		}
	}

	pub fn decode(reader: &mut Reader<'_>) -> Result<Value, DecodeError> {
		let ty = reader.byte()?;
		Ok(match ty {
			UNDEFINED => Value::Undefined,
			STRING => Value::String(String::from_utf8(reader.sized()?.to_vec()).map_err(|_| DecodeError::Utf8)?),
			BUFFER => Value::Buffer(reader.sized()?.to_vec()),
			VSBUFFER => Value::VSBuffer(reader.sized()?.to_vec()),
			ARRAY => {
				let len = reader.vql()? as usize;
				// Don't trust `len` for pre-allocation: a corrupt message could claim billions.
				let mut items = Vec::with_capacity(len.min(1024));
				if reader.depth == MAX_DEPTH {
					return Err(DecodeError::TooDeep);
				}
				reader.depth += 1;
				for _ in 0..len {
					items.push(Value::decode(reader)?);
				}
				reader.depth -= 1;
				Value::Array(items)
			}
			OBJECT => {
				let bytes = reader.sized()?;
				Value::Object(serde_json::from_slice(bytes).map_err(|e| DecodeError::Json(e.to_string()))?)
			}
			INT => Value::Int(reader.vql()? as i32),
			other => return Err(DecodeError::UnknownType(other)),
		})
	}
}

fn write_bytes(out: &mut Vec<u8>, ty: u8, bytes: &[u8]) {
	out.push(ty);
	write_vql(out, bytes.len() as u32);
	out.extend_from_slice(bytes);
}

/// `writeInt32VQL` in ipc.ts.
fn write_vql(out: &mut Vec<u8>, mut value: u32) {
	if value == 0 {
		out.push(0);
		return;
	}
	while value != 0 {
		let mut byte = (value & 0x7f) as u8;
		value >>= 7;
		if value > 0 {
			byte |= 0x80;
		}
		out.push(byte);
	}
}

/// Cursor over one incoming message (`BufferReader` in ipc.ts).
pub struct Reader<'a> {
	data: &'a [u8],
	pos: usize,
	depth: u32,
}

impl<'a> Reader<'a> {
	pub fn new(data: &'a [u8]) -> Self {
		Reader { data, pos: 0, depth: 0 }
	}

	fn byte(&mut self) -> Result<u8, DecodeError> {
		let b = *self.data.get(self.pos).ok_or(DecodeError::Eof)?;
		self.pos += 1;
		Ok(b)
	}

	fn take(&mut self, n: usize) -> Result<&'a [u8], DecodeError> {
		let end = self.pos.checked_add(n).ok_or(DecodeError::Eof)?;
		let slice = self.data.get(self.pos..end).ok_or(DecodeError::Eof)?;
		self.pos = end;
		Ok(slice)
	}

	fn sized(&mut self) -> Result<&'a [u8], DecodeError> {
		let len = self.vql()? as usize;
		self.take(len)
	}

	/// `readIntVQL` in ipc.ts. JS `<<` works on 32 bits, so bits past 32 are dropped.
	fn vql(&mut self) -> Result<u32, DecodeError> {
		let mut value: u32 = 0;
		let mut shift: u32 = 0;
		loop {
			let b = self.byte()?;
			if shift < 32 {
				value |= ((b & 0x7f) as u32) << shift;
			}
			if b & 0x80 == 0 {
				return Ok(value);
			}
			shift += 7;
		}
	}
}

#[cfg(test)]
mod tests {
	use super::*;
	use serde_json::json;

	fn roundtrip(v: Value) {
		let mut buf = Vec::new();
		v.encode(&mut buf);
		let back = Value::decode(&mut Reader::new(&buf)).unwrap();
		assert_eq!(v, back);
	}

	#[test]
	fn roundtrips_every_type() {
		roundtrip(Value::Undefined);
		roundtrip(Value::String("héllo".into()));
		roundtrip(Value::Buffer(vec![1, 2, 3]));
		roundtrip(Value::VSBuffer(vec![0; 300]));
		roundtrip(Value::Array(vec![Value::Int(1), Value::String("x".into()), Value::Undefined]));
		roundtrip(Value::Object(json!({"a": true, "b": null, "c": 1.5})));
		for i in [0, 1, 127, 128, 16384, i32::MAX, -1, i32::MIN] {
			roundtrip(Value::Int(i));
		}
	}

	#[test]
	fn vql_matches_typescript_bytes() {
		let enc = |i: i32| {
			let mut b = Vec::new();
			Value::Int(i).encode(&mut b);
			b
		};
		assert_eq!(enc(0), [INT, 0]);
		assert_eq!(enc(127), [INT, 0x7f]);
		assert_eq!(enc(128), [INT, 0x80, 0x01]);
		assert_eq!(enc(300), [INT, 0xac, 0x02]);
		// `value >>> 7` treats -1 as 0xFFFFFFFF: five bytes.
		assert_eq!(enc(-1), [INT, 0xff, 0xff, 0xff, 0xff, 0x0f]);
	}

	#[test]
	fn from_json_classifies_like_serialize() {
		assert_eq!(Value::from_json(json!(5)), Value::Int(5));
		assert_eq!(Value::from_json(json!(5.5)), Value::Object(json!(5.5)));
		assert_eq!(Value::from_json(json!(4_294_967_296_i64)), Value::Object(json!(4_294_967_296_i64)));
		assert_eq!(Value::from_json(json!(true)), Value::Object(json!(true)));
		assert_eq!(Value::from_json(json!(null)), Value::Object(json!(null)));
		assert_eq!(Value::from_json(json!(["a", 1])), Value::Array(vec![Value::String("a".into()), Value::Int(1)]));
	}

	#[test]
	fn rejects_truncated_and_unknown() {
		assert_eq!(Value::decode(&mut Reader::new(&[])), Err(DecodeError::Eof));
		assert_eq!(Value::decode(&mut Reader::new(&[STRING, 5, b'a'])), Err(DecodeError::Eof));
		assert_eq!(Value::decode(&mut Reader::new(&[9])), Err(DecodeError::UnknownType(9)));
		assert_eq!(Value::decode(&mut Reader::new(&[ARRAY, 0xff, 0xff, 0xff, 0xff, 0x0f])), Err(DecodeError::Eof));
	}

	#[test]
	fn rejects_deep_nesting() {
		let nested = |levels: usize| [ARRAY, 1].repeat(levels).into_iter().chain([UNDEFINED]).collect::<Vec<u8>>();
		assert_eq!(Value::decode(&mut Reader::new(&nested(100_000))), Err(DecodeError::TooDeep));
		assert!(Value::decode(&mut Reader::new(&nested(MAX_DEPTH as usize))).is_ok());
		// Siblings don't add up: depth is restored after each array.
		let mut wide = vec![ARRAY, 2];
		wide.extend(nested(MAX_DEPTH as usize - 1));
		wide.extend(nested(MAX_DEPTH as usize - 1));
		assert!(Value::decode(&mut Reader::new(&wide)).is_ok());
	}
}
