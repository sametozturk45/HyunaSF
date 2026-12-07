//! The index file of a client pack (`<pack>.nid`, originally `.eix`): which files the pack holds and where their bytes
//! are in the data file (`<pack>.nidx`, originally `.epk`).
//! Corresponds to `EterPack/EterPack.h` (`TEterPackIndex`, `eterpack::c_*`) and `CEterPack::__BuildIndex`.
//!
//! The index is normally stored as an encrypted [`super::compressed_object`]; decoded it is (little endian):
//! ```text
//! u32 magic "EPKD", u32 version (2), i32 entry_count
//! entry_count * 192 bytes:
//!   i32  id
//!   char filename[161]   lowercase, '/' separated, NUL terminated (+3 bytes padding)
//!   u32  filename_crc    0 = free slot
//!   i32  real_data_size  bytes reserved in the data file
//!   i32  data_size       bytes stored
//!   u32  data_crc        CRC-32 of the stored bytes
//!   i32  data_position   offset in the data file
//!   i8   storage_type    (+3 bytes padding)
//! ```

use std::fmt;

/// `EPKD`.
pub const INDEX_MAGIC: [u8; 4] = *b"EPKD";
pub const INDEX_VERSION: u32 = 2;
const HEADER_SIZE: usize = 12;
const ENTRY_SIZE: usize = 192;
const FILENAME_OFFSET: usize = 4;
const FILENAME_CAPACITY: usize = 161;
const FILENAME_CRC_OFFSET: usize = 168;

/// How an entry's bytes are stored in the data file (`EEterPackTypes::COMPRESSED_TYPE_*`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum StorageType {
    /// Stored as is.
    Plain,
    /// A compressed object.
    Compressed,
    /// A compressed object encrypted with the pack data key.
    CompressedEncrypted,
    /// Panama stream cipher with a per login IV from the server.
    Panama,
    /// Hybrid crypt with keys from the server.
    HybridCrypt,
    /// Hybrid crypt plus a supplementary data block from the server.
    HybridCryptWithSupplement,
    Unknown(u8),
}

impl StorageType {
    pub fn from_code(code: u8) -> Self {
        match code {
            0 => Self::Plain,
            1 => Self::Compressed,
            2 => Self::CompressedEncrypted,
            3 => Self::Panama,
            4 => Self::HybridCrypt,
            5 => Self::HybridCryptWithSupplement,
            other => Self::Unknown(other),
        }
    }

    pub fn code(self) -> u8 {
        match self {
            Self::Plain => 0,
            Self::Compressed => 1,
            Self::CompressedEncrypted => 2,
            Self::Panama => 3,
            Self::HybridCrypt => 4,
            Self::HybridCryptWithSupplement => 5,
            Self::Unknown(code) => code,
        }
    }

    /// Short Turkish label for listings.
    pub fn label(self) -> &'static str {
        match self {
            Self::Plain => "düz",
            Self::Compressed => "sıkıştırılmış",
            Self::CompressedEncrypted => "sıkıştırılmış+şifreli",
            Self::Panama => "panama",
            Self::HybridCrypt => "hybridcrypt",
            Self::HybridCryptWithSupplement => "hybridcrypt+sdb",
            Self::Unknown(_) => "bilinmeyen",
        }
    }

    /// The client checks the stored bytes' CRC only for these types.
    pub fn has_checksum(self) -> bool {
        matches!(self, Self::CompressedEncrypted | Self::Panama)
    }
}

/// One file of a pack.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PackEntry {
    pub id: i32,
    /// Lowercase, `/` separated path as stored (latin1 decoded).
    pub filename: String,
    pub filename_crc: u32,
    /// Bytes stored in the data file.
    pub stored_size: u64,
    pub data_crc: u32,
    /// Offset in the data file.
    pub data_position: u64,
    pub storage_type: StorageType,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PackIndexError {
    Truncated,
    WrongMagic,
    UnsupportedVersion(u32),
    /// The header declares more entries than the file holds.
    EntryCountMismatch {
        declared: i64,
        available: usize,
    },
}

impl fmt::Display for PackIndexError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Truncated => write!(formatter, "paket dizini eksik (kesilmiş)"),
            Self::WrongMagic => write!(formatter, "paket dizini EPKD ile başlamıyor"),
            Self::UnsupportedVersion(version) => write!(formatter, "paket dizini sürümü {version} (beklenen {INDEX_VERSION})"),
            Self::EntryCountMismatch { declared, available } => write!(formatter, "paket dizini {declared} kayıt bildiriyor ama {available} kayıt içeriyor"),
        }
    }
}

impl std::error::Error for PackIndexError {}

fn little_endian_u32(bytes: &[u8], offset: usize) -> u32 {
    u32::from_le_bytes([bytes[offset], bytes[offset + 1], bytes[offset + 2], bytes[offset + 3]])
}

/// Normalizes a path the way the client does before looking it up (`inlineConvertPackFilename`): `\` becomes `/`,
/// ASCII letters become lowercase.
pub fn normalize_pack_path(path: &str) -> String {
    path.chars().map(|character| if character == '\\' { '/' } else { character.to_ascii_lowercase() }).collect()
}

/// Parses a decoded index (starting with `EPKD`). Free slots (`filename_crc == 0`) are skipped.
pub fn parse_pack_index(data: &[u8]) -> Result<Vec<PackEntry>, PackIndexError> {
    let header = data.get(..HEADER_SIZE).ok_or(PackIndexError::Truncated)?;
    if header[..4] != INDEX_MAGIC {
        return Err(PackIndexError::WrongMagic);
    }
    let version = little_endian_u32(header, 4);
    if version != INDEX_VERSION {
        return Err(PackIndexError::UnsupportedVersion(version));
    }
    let declared = i64::from(little_endian_u32(header, 8) as i32);
    let available = (data.len() - HEADER_SIZE) / ENTRY_SIZE;
    let entry_count = usize::try_from(declared).ok().filter(|count| *count <= available).ok_or(PackIndexError::EntryCountMismatch { declared, available })?;

    let entries = data[HEADER_SIZE..]
        .as_chunks::<ENTRY_SIZE>()
        .0
        .iter()
        .take(entry_count)
        .map(|record| record.as_slice())
        .filter(|record| little_endian_u32(record, FILENAME_CRC_OFFSET) != 0)
        .map(|record| {
            let name_bytes = &record[FILENAME_OFFSET..FILENAME_OFFSET + FILENAME_CAPACITY];
            let name_length = name_bytes.iter().position(|&byte| byte == 0).unwrap_or(FILENAME_CAPACITY);
            PackEntry {
                id: little_endian_u32(record, 0) as i32,
                filename: name_bytes[..name_length].iter().map(|&byte| char::from(byte)).collect(),
                filename_crc: little_endian_u32(record, FILENAME_CRC_OFFSET),
                stored_size: u64::from(little_endian_u32(record, 176)),
                data_crc: little_endian_u32(record, 180),
                data_position: u64::from(little_endian_u32(record, 184)),
                storage_type: StorageType::from_code(record[188]),
            }
        })
        .collect();
    Ok(entries)
}

/// Builds index bytes for tests (this crate's and the dependants'): the reverse of [`parse_pack_index`].
pub fn encode_pack_index(entries: &[PackEntry]) -> Vec<u8> {
    let mut data = INDEX_MAGIC.to_vec();
    data.extend_from_slice(&INDEX_VERSION.to_le_bytes());
    data.extend_from_slice(&(entries.len() as u32).to_le_bytes());
    for entry in entries {
        let mut record = [0u8; ENTRY_SIZE];
        record[..4].copy_from_slice(&entry.id.to_le_bytes());
        let name: Vec<u8> = entry.filename.chars().map(|character| character as u8).take(FILENAME_CAPACITY - 1).collect();
        record[FILENAME_OFFSET..FILENAME_OFFSET + name.len()].copy_from_slice(&name);
        record[FILENAME_CRC_OFFSET..FILENAME_CRC_OFFSET + 4].copy_from_slice(&entry.filename_crc.to_le_bytes());
        record[172..176].copy_from_slice(&(entry.stored_size as u32).to_le_bytes());
        record[176..180].copy_from_slice(&(entry.stored_size as u32).to_le_bytes());
        record[180..184].copy_from_slice(&entry.data_crc.to_le_bytes());
        record[184..188].copy_from_slice(&(entry.data_position as u32).to_le_bytes());
        record[188] = entry.storage_type.code();
        data.extend_from_slice(&record);
    }
    data
}

#[cfg(test)]
#[path = "../../../../../tests/unit/shared/assets/formats/eter_pack_index.rs"]
mod tests;
