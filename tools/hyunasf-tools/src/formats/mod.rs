//! Readers for the legacy data file formats. Each reader is pure (bytes / text in, model out) so it is unit tested
//! without files; commands do the file I/O.

pub mod blend_table;
pub mod client_proto;
// Moved to the shared assets crate (the game client decodes the same tables); re-exported so the tools keep their paths.
pub use hyunasf_assets::formats::code_page;
pub mod comma_separated;
pub mod cube_recipes;
pub mod fishing_table;
pub mod group_text;
pub mod item_description;
pub mod item_list;
pub mod npc_list;
pub mod proto_text;
pub mod quest_function_list;
pub mod quest_list;
pub mod quest_npc_list;
pub mod race_description;
pub mod section_text;
pub mod shop_table_ex;
pub mod special_item_group;

// The byte level readers moved to the shared `hyunasf-assets` crate; the old paths stay valid.
pub use hyunasf_assets::formats::{compressed_object, crc32, eter_pack_index, glob_pattern, granny, latin1, lzo1x, snappy, sub_image, tiny_encryption};
