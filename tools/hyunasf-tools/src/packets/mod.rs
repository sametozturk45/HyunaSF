//! Packet tools (`packet-table`, `packet-dump`): the header tables of both directions, framing of a byte stream and
//! field by field decoding with the generated protocol types.
//!
//! * [`catalog`]: header -> name / length rule / decoder, from the game's and the Rust client's tables.
//! * [`decoders`]: header -> generated struct, joined from the original sources.
//! * [`dump`]: cuts a stream into packets and decodes them.
//! * [`debug_fields`]: turns a struct's `Debug` text into fields.
//! * [`hex_text`]: reads pasted hex text.
//! * [`stream_cipher`]: decrypts a captured direction with the connection's shared secret.
//!
//! `packet-table` lists what `generate client-packet-table` puts into the game's client packet table; generating
//! that Rust file from the C++ source is a separate step.

pub mod catalog;
pub mod debug_fields;
pub mod decoders;
pub mod dump;
pub mod hex_text;
pub mod stream_cipher;
