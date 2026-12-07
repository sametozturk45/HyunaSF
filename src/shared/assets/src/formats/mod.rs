//! Readers for the binary file formats of the client's data. Each reader is pure (bytes in, model out).

pub mod byte_reader;
pub mod character;
pub mod client_proto;
pub mod code_page;
pub mod compressed_object;
pub mod crc32;
pub mod effect;
pub mod eter_pack_index;
pub mod format_error;
pub mod glob_pattern;
pub mod granny;
pub mod latin1;
pub mod lzo1x;
pub mod interface_texts;
pub mod map_points;
pub mod monster_names;
pub mod server_texts;
pub mod skill_catalog;
pub mod motion;
pub mod object;
pub mod snappy;
pub mod sub_image;
pub mod terrain;
#[cfg(test)]
#[path = "../../../../../tests/unit/shared/assets/formats/test_packs.rs"]
pub(crate) mod test_packs;
pub mod tiny_encryption;
pub mod token_text;
