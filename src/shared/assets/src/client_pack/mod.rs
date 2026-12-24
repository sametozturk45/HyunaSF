//! Reading the game client's asset packs (`pack/*.nid` + `*.nidx`, the PackMakerLite flavour of the EterPack format).
//!
//! * [`archive`]: one pack (index + data file). Corresponds to `EterPack/EterPack.cpp`.
//! * [`data_file`]: a pack's data file, whole or cut into parts small enough for the repository.
//! * [`collection`]: every pack listed in `pack/Index`, with lookup of a path across them. Corresponds to
//!   `EterPack/EterPackManager.cpp`.
//! * [`hash_table_order`]: which of several entries with the same key the client's hash tables hand out.
//! * `keys`: the format's fixed keys (private to the crate; the proto keys are used by `localization`).
//!
//! The byte level formats are pure modules in [`crate::formats`] (`eter_pack_index`, `compressed_object`, `lzo1x`,
//! `tiny_encryption`, `crc32`); this module adds the file I/O.

pub mod archive;
pub mod collection;
pub mod data_file;
pub mod hash_table_order;
pub mod keys;

pub use archive::PackArchive;
pub use collection::{LocatedEntry, PackCollection};
