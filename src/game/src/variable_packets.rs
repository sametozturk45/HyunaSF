//! Client packets whose length is not fixed: a fixed part announces how long the whole packet is.
//!
//! The original decided this inside each packet handler (`iExtraLen`); the stream needs the answer *before* the
//! handler runs to cut the byte stream into packets, so it lives here. A packet missing from this list is
//! treated as fixed-length, which desynchronises the stream if it is really variable: add a packet here when its
//! handler is ported.

use hyunasf_protocol::generated::headers::client_to_game as header;

use crate::shop;

/// Bytes that follow the fixed part of the packet whose fixed part is `fixed_part` (header byte included).
///
/// The packets listed carry their total length in the `u16` right after the header byte.
pub fn extra_length(packet_header: u8, fixed_part: &[u8]) -> usize {
    match packet_header {
        header::CHAT | header::WHISPER | header::SYNC_POSITION => {
            let announced_total = fixed_part.get(1..3).map_or(0, |size| usize::from(u16::from_le_bytes([size[0], size[1]])));
            // A total shorter than the fixed part is a malformed packet; the handler refuses it.
            announced_total.saturating_sub(fixed_part.len())
        }
        // A shop request: a 16 bit sub header, then a body that depends on it (see `shop::request`).
        header::SHOP => match fixed_part.get(1..3).map(|sub| i16::from_le_bytes([sub[0], sub[1]])) {
            Some(shop::request::BUY) => 2,
            Some(shop::request::SELL) => 1,
            Some(shop::request::SELL2) => 3,
            _ => 0,
        },
        _ => 0,
    }
}

#[cfg(test)]
#[path = "../../../tests/unit/game/variable_packets.rs"]
mod tests;
