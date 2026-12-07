//! Wire protocol definitions shared between the db, auth and game services.
//!
//! * [`db_frame`]: framing of the game/auth <-> db link.
//! * [`wire`]: serialisation primitives.
//! * [`generated`]: packet structs, header ids and constants produced from the
//!   original C++ headers by `tools/protocol-gen`. Do not edit by hand.

pub mod db_frame;
pub mod generated;
pub mod wire;
