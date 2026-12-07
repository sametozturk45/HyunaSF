//! The client's binary item / mob tables (`locale/<language>/item_proto`, `mob_proto` and their `_gf` variants). The
//! reader moved to the shared asset crate (`hyunasf_assets::formats::client_proto`) so the Rust client uses the same
//! code; this module keeps the tool paths working.

pub use hyunasf_assets::formats::client_proto::*;
