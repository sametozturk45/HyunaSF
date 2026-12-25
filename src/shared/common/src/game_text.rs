//! The texts of the game as the client and the database have them: windows-1254 (Turkish) bytes.
//!
//! The server passes such texts on as they are. Only where they leave the game (the log database, the management
//! channel, both UTF-8) or come in from there they are converted.

use encoding_rs::WINDOWS_1254;

/// The text of windows-1254 bytes. Every byte has a character, so nothing is lost or refused.
pub fn decode(bytes: &[u8]) -> String {
    WINDOWS_1254.decode_without_bom_handling(bytes).0.into_owned()
}

/// The windows-1254 bytes of a text; `None` when it has a character the client cannot show.
pub fn encode(text: &str) -> Option<Vec<u8>> {
    let (bytes, _, has_unmappable) = WINDOWS_1254.encode(text);
    (!has_unmappable).then(|| bytes.into_owned())
}

#[cfg(test)]
#[path = "../../../../tests/unit/shared/common/game_text.rs"]
mod tests;
