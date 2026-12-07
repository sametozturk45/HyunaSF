//! The client's compressed (and optionally encrypted) data container, magic `MCOZ` (LZO1X stream) or `MCSP` (Snappy
//! stream). Corresponds to `EterBase/lzo.cpp` / `lzo.h` (`CLZObject`, `CLZO::Decompress`); the `MCSP` flavour is only
//! seen in the `*_proto_gf` tables and was worked out from those files.
//!
//! Layout (little endian):
//! ```text
//! u32 magic "MCOZ" / "MCSP"
//! u32 encrypted_size    0 = not encrypted
//! u32 compressed_size   size of the compressed stream
//! u32 real_size         size after decompression
//! -- not encrypted --   u32 magic, compressed stream
//! -- encrypted --       block cipher over (u32 magic, compressed stream), padded to whole 8 byte blocks
//! ```
//! The repeated magic inside the encrypted part is how the client detects a wrong key.

use std::fmt;

use super::lzo1x::{self, Lzo1xError};
use super::snappy::{self, SnappyError};
use super::tiny_encryption::{self, Key};

/// `MCOZ`.
pub const MAGIC: [u8; 4] = *b"MCOZ";
/// `MCSP`: the same container around a Snappy stream.
pub const SNAPPY_MAGIC: [u8; 4] = *b"MCSP";
const HEADER_SIZE: usize = 16;
const MAGIC_SIZE: usize = MAGIC.len();

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CompressedObjectError {
    /// Shorter than its header or than the sizes the header declares.
    Truncated,
    /// The data does not start with `MCOZ` / `MCSP`.
    NotACompressedObject,
    /// The object is encrypted but no key was supplied.
    KeyRequired,
    /// Decryption did not reveal the inner magic.
    WrongKey,
    Decompression(Lzo1xError),
    SnappyDecompression(SnappyError),
}

impl fmt::Display for CompressedObjectError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Truncated => write!(formatter, "sıkıştırılmış veri eksik (kesilmiş)"),
            Self::NotACompressedObject => write!(formatter, "veri MCOZ ile başlamıyor"),
            Self::KeyRequired => write!(formatter, "veri şifreli ama anahtar verilmedi"),
            Self::WrongKey => write!(formatter, "şifre çözülemedi (anahtar uymuyor)"),
            Self::Decompression(error) => write!(formatter, "{error}"),
            Self::SnappyDecompression(error) => write!(formatter, "{error}"),
        }
    }
}

impl std::error::Error for CompressedObjectError {}

/// The sizes declared by a compressed object's header.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CompressedObjectHeader {
    /// The container's magic ([`MAGIC`] or [`SNAPPY_MAGIC`]); it names the compression of the stream.
    pub magic: [u8; 4],
    pub encrypted_size: usize,
    pub compressed_size: usize,
    pub real_size: usize,
}

impl CompressedObjectHeader {
    pub fn parse(data: &[u8]) -> Result<Self, CompressedObjectError> {
        let header = data.get(..HEADER_SIZE).ok_or(CompressedObjectError::Truncated)?;
        let magic = [header[0], header[1], header[2], header[3]];
        if magic != MAGIC && magic != SNAPPY_MAGIC {
            return Err(CompressedObjectError::NotACompressedObject);
        }
        let word = |index: usize| u32::from_le_bytes([header[index], header[index + 1], header[index + 2], header[index + 3]]) as usize;
        Ok(Self { magic, encrypted_size: word(4), compressed_size: word(8), real_size: word(12) })
    }

    pub fn is_encrypted(&self) -> bool {
        self.encrypted_size != 0
    }

    /// Decompresses the object's stream with the method its magic names.
    fn decompress(&self, stream: &[u8]) -> Result<Vec<u8>, CompressedObjectError> {
        if self.magic == SNAPPY_MAGIC { snappy::decompress(stream, self.real_size).map_err(CompressedObjectError::SnappyDecompression) } else { lzo1x::decompress(stream, self.real_size).map_err(CompressedObjectError::Decompression) }
    }
}

/// True when `data` starts with the container's magic.
pub fn is_compressed_object(data: &[u8]) -> bool {
    data.starts_with(&MAGIC) || data.starts_with(&SNAPPY_MAGIC)
}

/// Decrypts (when the header says so) and decompresses a whole object.
pub fn decode(data: &[u8], key: Option<&Key>) -> Result<Vec<u8>, CompressedObjectError> {
    let header = CompressedObjectHeader::parse(data)?;
    let body = &data[HEADER_SIZE..];
    let stream_end = MAGIC_SIZE.checked_add(header.compressed_size).ok_or(CompressedObjectError::Truncated)?;
    if header.is_encrypted() {
        let key = key.ok_or(CompressedObjectError::KeyRequired)?;
        let padded_size = tiny_encryption::padded_size(header.encrypted_size);
        let mut decrypted = body.get(..padded_size).ok_or(CompressedObjectError::Truncated)?.to_vec();
        tiny_encryption::decrypt_in_place(&mut decrypted, key);
        if !decrypted.starts_with(&header.magic) {
            return Err(CompressedObjectError::WrongKey);
        }
        header.decompress(decrypted.get(MAGIC_SIZE..stream_end).ok_or(CompressedObjectError::Truncated)?)
    } else {
        header.decompress(body.get(MAGIC_SIZE..stream_end).ok_or(CompressedObjectError::Truncated)?)
    }
}

#[cfg(test)]
#[path = "../../../../../tests/unit/shared/assets/formats/compressed_object.rs"]
mod tests;
