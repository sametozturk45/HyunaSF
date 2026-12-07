//! Readers for the proto files the db service serves to the game cores:
//! `item_proto.txt`, `mob_proto.txt` and the locale name files.
//!
//! The files are tab separated, CRLF terminated, latin1 and reference things by *name*
//! (`ITEM_WEAPON`, `ANTI_MUDANG | ANTI_WOLFMAN`); this crate resolves the names to the numeric
//! values the game protocol uses and fills the wire structs (`ItemTable`, `MobTable`).
//!
//! It is a library on purpose: the db service loads protos at boot and on `RELOAD_PROTO`, and
//! the planned standalone tools program reuses the same code.

pub mod csv;
pub mod error;
pub mod flags;
pub mod item_proto;
pub mod mob_proto;
pub mod names;
pub mod reader;
pub mod tables;

pub use error::ProtoError;
