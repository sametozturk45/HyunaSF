//! One client pack: an index file (`<name>.nid`) and a data file (`<name>.nidx`, whole or cut into parts, see
//! [`super::data_file`]).
//! Corresponds to `EterPack/EterPack.cpp` (`CEterPack::Create`, `__BuildIndex`, `Get`, `Get2`), reading side only.
//!
//! Opening a pack reads and decodes only its index; the data file is opened on the first read and entries are read
//! with positioned reads, so several threads can read from one pack.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::OnceLock;

use anyhow::{Context, Result, anyhow, bail};

use super::data_file::PackDataFile;
use super::keys::{PACK_DATA_KEY, PACK_INDEX_KEY};
use crate::formats::compressed_object;
use crate::formats::crc32::crc32;
use crate::formats::eter_pack_index::{INDEX_MAGIC, PackEntry, StorageType, normalize_pack_path, parse_pack_index};

/// Extension of the index files (`eter_pack_index_ext` in `PackMakerLite.json`).
pub const INDEX_FILE_EXTENSION: &str = "nid";
/// Extension of the data files (`eter_pack_data_ext`).
pub const DATA_FILE_EXTENSION: &str = "nidx";

/// Turns the decoded bytes of an index file into entries: plain `EPKD` or an encrypted compressed object around it.
pub(super) fn decode_index_file(bytes: &[u8]) -> Result<Vec<PackEntry>> {
    if bytes.starts_with(&INDEX_MAGIC) {
        return Ok(parse_pack_index(bytes)?);
    }
    let decoded = compressed_object::decode(bytes, Some(&PACK_INDEX_KEY))?;
    Ok(parse_pack_index(&decoded)?)
}

/// Turns the stored bytes of an entry into the file's content.
pub(super) fn decode_entry(entry: &PackEntry, stored: Vec<u8>) -> Result<Vec<u8>> {
    if entry.storage_type.has_checksum() && crc32(&stored) != entry.data_crc {
        bail!("'{}' bozuk: sağlama toplamı uymuyor", entry.filename);
    }
    match entry.storage_type {
        StorageType::Plain => Ok(stored),
        StorageType::Compressed => Ok(compressed_object::decode(&stored, None)?),
        StorageType::CompressedEncrypted => Ok(compressed_object::decode(&stored, Some(&PACK_DATA_KEY))?),
        StorageType::Panama | StorageType::HybridCrypt | StorageType::HybridCryptWithSupplement => {
            bail!("'{}' sunucudan gelen anahtarla şifreli ({}); bu biçim okunamıyor", entry.filename, entry.storage_type.label())
        }
        StorageType::Unknown(code) => bail!("'{}' bilinmeyen bir saklama türünde ({code})", entry.filename),
    }
}

pub struct PackArchive {
    name: String,
    data_path: PathBuf,
    entries: Vec<PackEntry>,
    entry_by_filename: HashMap<String, usize>,
    data_file: OnceLock<std::result::Result<PackDataFile, String>>,
}

impl PackArchive {
    /// Reads `<directory>/<name>.nid`.
    pub fn open(directory: &Path, name: &str) -> Result<Self> {
        let index_path = directory.join(format!("{name}.{INDEX_FILE_EXTENSION}"));
        let bytes = std::fs::read(&index_path).with_context(|| format!("{} okunamadı", index_path.display()))?;
        let entries = decode_index_file(&bytes).with_context(|| format!("{} çözülemedi", index_path.display()))?;
        let entry_by_filename = entries.iter().enumerate().map(|(position, entry)| (entry.filename.clone(), position)).collect();
        Ok(Self { name: name.to_string(), data_path: directory.join(format!("{name}.{DATA_FILE_EXTENSION}")), entries, entry_by_filename, data_file: OnceLock::new() })
    }

    pub fn name(&self) -> &str {
        &self.name
    }

    pub fn data_path(&self) -> &Path {
        &self.data_path
    }

    /// Every file of the pack, in index order.
    pub fn entries(&self) -> &[PackEntry] {
        &self.entries
    }

    /// The entry stored under `path` (case insensitive, `\` or `/`).
    pub fn find(&self, path: &str) -> Option<&PackEntry> {
        self.entry_by_filename.get(&normalize_pack_path(path)).map(|position| &self.entries[*position])
    }

    /// The data file, opened on first use.
    fn data_file(&self) -> Result<&PackDataFile> {
        self.data_file.get_or_init(|| PackDataFile::open(&self.data_path).map_err(|error| format!("{error:#}"))).as_ref().map_err(|error| anyhow!("{} açılamadı: {error}", self.data_path.display()))
    }

    /// Size of the data file in bytes (the sum of its parts when it is cut).
    pub fn data_size(&self) -> Result<u64> {
        Ok(self.data_file()?.length())
    }

    /// The decoded content of `entry` (which must come from this pack).
    pub fn read(&self, entry: &PackEntry) -> Result<Vec<u8>> {
        let file = self.data_file()?;
        let size = usize::try_from(entry.stored_size)?;
        let mut stored = vec![0u8; size];
        file.read_exact_at(&mut stored, entry.data_position).with_context(|| format!("{} içinden '{}' okunamadı", self.data_path.display(), entry.filename))?;
        decode_entry(entry, stored)
    }
}

#[cfg(test)]
#[path = "../../../../../tests/unit/shared/assets/client_pack/archive.rs"]
mod tests;
