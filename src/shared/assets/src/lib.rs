//! Readers for the game client's data, shared by the Rust client and the developer tools.
//!
//! * [`client_pack`] reads the asset packs (`pack/*.nid` + `*.nidx`) and finds a file across all of them.
//! * [`decoded_image`] decodes the picture formats (TGA, DDS, PNG, JPEG, BMP) into RGBA pixels.
//! * [`formats`] holds readers for the binary formats inside the packs. They work on bytes already in memory, so
//!   they are unit tested without touching the disk.

pub mod block_compressed_image;
pub mod client_pack;
pub mod decoded_image;
pub mod formats;
