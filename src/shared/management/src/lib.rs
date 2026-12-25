//! The management channel: how a tool talks to a running server (HyunaSF; the original had an unprotected text port).
//!
//! * [`requests`]: what can be asked and answered;
//! * [`client`]: the side of the tool ([`client::ManagementClient`]);
//! * [`session`]: who may speak (a shared key) and how every message is protected against change; both sides use it.
//!
//! The db service is the server (`src/db/src/management`). Design and use: `docs/architecture/management-channel.md`.

pub mod client;
pub mod session;

/// What can be asked and answered (defined next to the other messages of the server).
pub use hyunasf_protocol::management as requests;
