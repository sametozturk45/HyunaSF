//! The client's race table (`npclist.txt`): which model folder a mob / NPC vnum uses. The reader moved to the shared
//! asset crate (`hyunasf_assets::formats::motion::race_table`) so the Rust client uses the same code; this module
//! keeps the tool paths working.

pub use hyunasf_assets::formats::motion::race_table::RaceTable;
