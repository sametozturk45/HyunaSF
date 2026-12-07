//! The client's item asset table (`item_list.txt`): which icon and which 3D model an item vnum uses. The reader
//! moved to the shared asset crate (`hyunasf_assets::formats::character::item_list`) so the Rust client uses the
//! same code; this module keeps the tool paths working.

pub use hyunasf_assets::formats::character::item_list::*;
