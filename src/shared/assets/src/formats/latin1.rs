//! Lossless byte <-> text mapping for the legacy data files.
//!
//! The proto files are not UTF-8: `ITEM_NAME(K)` holds EUC-KR (Korean) bytes, the name files hold cp1252 / latin1
//! text. Tools that turn the files into JSON or CSV must give every byte back unchanged, so each byte is mapped to the
//! Unicode code point with the same number (latin1). English text reads normally; Korean names read as mojibake but
//! survive a round trip byte for byte.

/// Every byte becomes the character `U+00XX`.
pub fn decode_latin1(bytes: &[u8]) -> String {
    bytes.iter().map(|&byte| char::from(byte)).collect()
}

/// The reverse of [`decode_latin1`]; fails on the first character above `U+00FF`.
pub fn encode_latin1(text: &str) -> Result<Vec<u8>, char> {
    text.chars().map(|character| u8::try_from(u32::from(character)).map_err(|_| character)).collect()
}

#[cfg(test)]
#[path = "../../../../../tests/unit/shared/assets/formats/latin1.rs"]
mod tests;
