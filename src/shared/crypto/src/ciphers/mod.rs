//! Block ciphers that have no maintained implementation in the RustCrypto ecosystem.
//! Only the encrypt direction exists: CTR mode never decrypts a block.

pub mod mars;
pub mod seed;
pub mod shacal2;
pub mod tables;
pub mod tea;

use crate::error::CryptoError;

/// Shared key length check for the fixed 16 byte key ciphers.
pub(crate) fn require_key_length(algorithm: &'static str, key: &[u8], expected: usize) -> Result<(), CryptoError> {
    if key.len() != expected {
        return Err(CryptoError::InvalidKeyLength { algorithm, expected, actual: key.len() });
    }
    Ok(())
}

/// Writes `words` into `block` as consecutive big-endian 32 bit words.
pub(crate) fn write_words_big_endian(block: &mut [u8], words: &[u32]) {
    for (index, word) in words.iter().enumerate() {
        block[index * 4..index * 4 + 4].copy_from_slice(&word.to_be_bytes());
    }
}

/// Writes `words` into `block` as consecutive little-endian 32 bit words.
pub(crate) fn write_words_little_endian(block: &mut [u8], words: &[u32]) {
    for (index, word) in words.iter().enumerate() {
        block[index * 4..index * 4 + 4].copy_from_slice(&word.to_le_bytes());
    }
}

/// Reads `N` big-endian 32 bit words from `bytes`.
pub(crate) fn read_words_big_endian<const N: usize>(bytes: &[u8]) -> [u32; N] {
    std::array::from_fn(|index| u32::from_be_bytes(bytes[index * 4..index * 4 + 4].try_into().unwrap()))
}

/// Reads `N` little-endian 32 bit words from `bytes`.
pub(crate) fn read_words_little_endian<const N: usize>(bytes: &[u8]) -> [u32; N] {
    std::array::from_fn(|index| u32::from_le_bytes(bytes[index * 4..index * 4 + 4].try_into().unwrap()))
}
