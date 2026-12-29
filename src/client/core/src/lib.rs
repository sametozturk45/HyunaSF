//! Core of the Rust game client.
//!
//! Layering (each layer only knows the one below it):
//! * [`error`]: error types shared by all layers;
//! * `packet_framing` (C2): splits the decrypted server byte stream into packets;
//! * `transport` / `handshake` (C3): encrypted TCP connection and key agreement;
//! * `session` (C4): phase state machine (auth → select → game).
//!
//! The crate is deliberately free of any rendering or UI code so it can drive automated tests headlessly.

pub mod chest;
pub mod error;
pub mod events;
pub mod handshake;
pub mod packet_framer;
pub mod party;
pub mod quest_notice;
pub mod quest_script;
pub mod server_packets;
pub mod session;
pub mod shop;
pub mod storage;
pub mod trade;
pub mod transport;
pub mod whisper;
