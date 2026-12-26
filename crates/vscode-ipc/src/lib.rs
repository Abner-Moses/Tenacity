//! VS Code's channel RPC protocol, ported from `src/vs/base/parts/ipc/common/ipc.ts`.
//!
//! The workbench (TypeScript, in the webview) talks to the main process through
//! `ChannelClient`s. Every call is one binary message: a serialized *header* followed by a
//! serialized *body*. This crate implements:
//!
//! - [`value`]: the value encoding (`serialize` / `deserialize` in ipc.ts),
//! - [`message`]: request/response framing (`RequestType` / `ResponseType`),
//! - [`server`]: a `ChannelServer` that routes requests to Rust [`server::ServerChannel`]s,
//! - [`client`]: a `ChannelClient` that calls channels served by the other side.
//!
//! The crate does no I/O. The caller feeds it incoming bytes and gives it a sink for outgoing
//! bytes, so the same code serves the renderer (over Tauri IPC) and Node processes (over pipes).

pub mod client;
pub mod message;
pub mod server;
pub mod value;

pub use client::ChannelClient;
pub use message::{ErrorData, Request, Response};
pub use server::{CallError, ChannelServer, EventStream, ServerChannel};
pub use value::{DecodeError, Value};
