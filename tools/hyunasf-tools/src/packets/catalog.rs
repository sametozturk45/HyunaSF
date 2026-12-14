//! The packet table of one direction: header -> name, length rule and (when known) the decoder.
//!
//! Sources, read only, so the tool never keeps a third copy of the sizes:
//! * client -> game: the game's `client_packet_table::client_packet_info` (generated from the original
//!   `packet_info.cpp`, `CPacketInfoCG`): fixed length per header. Four packets announce their total length in a
//!   `u16` right after the header (checked in the original `input_main.cpp` / `input_login.cpp`: `pinfo->size` /
//!   `pinfo->wSize` compared with the buffer): [`CLIENT_PACKETS_WITH_SIZE_FIELD`]. The others may carry extra bytes
//!   whose length depends on a sub header; the table cannot know them.
//! * game -> client: the Rust client's `server_packets::SERVER_PACKETS` (taken from the original client's
//!   `CMainPacketHeaderMap`): fixed, `u16` size or `i32` size.
//!
//! Pure logic over static tables.

use hyunasf_client::server_packets::{PacketLength, SERVER_PACKETS};
use hyunasf_game_service::client_packet_table::client_packet_info;
use hyunasf_protocol::generated::headers::client_to_game as client_header;
use serde::Serialize;

use super::decoders::{PacketDecoder, client_to_game_decoder, game_to_client_decoder};

/// Which side sent the bytes.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum Direction {
    /// Client -> game server (`HEADER_CG_*`).
    ClientToGame,
    /// Game server -> client (`HEADER_GC_*`).
    GameToClient,
}

impl Direction {
    /// Command line names (the first of each pair is the short one).
    pub const NAMES: [&'static str; 4] = ["cg", "gc", "client", "server"];

    pub fn from_name(name: &str) -> Option<Self> {
        match name {
            "cg" | "client" => Some(Self::ClientToGame),
            "gc" | "server" => Some(Self::GameToClient),
            _ => None,
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::ClientToGame => "istemci -> oyun (CG)",
            Self::GameToClient => "oyun -> istemci (GC)",
        }
    }
}

/// How the total length of a packet is found.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "kebab-case", tag = "kind", content = "bytes")]
pub enum FrameLength {
    /// Always this many bytes, header included.
    Fixed(usize),
    /// At least this many bytes; extra bytes follow whose length depends on the content (sub header, counts). Only
    /// client packets; the framer cannot cut after them reliably.
    FixedWithUnknownExtra(usize),
    /// `header: u8, size: u16`, `size` = total length.
    SizeU16,
    /// `header: u8, size: i32`, `size` = total length.
    SizeI32,
}

impl FrameLength {
    /// Short human readable form for the table.
    pub fn describe(self) -> String {
        match self {
            Self::Fixed(bytes) => bytes.to_string(),
            Self::FixedWithUnknownExtra(bytes) => format!("{bytes}+?"),
            Self::SizeU16 => "u16 boyut".to_string(),
            Self::SizeI32 => "i32 boyut".to_string(),
        }
    }
}

/// One known header.
#[derive(Debug, Clone, Serialize)]
pub struct PacketEntry {
    pub header: u8,
    pub name: &'static str,
    pub length: FrameLength,
    /// The generated type it decodes as (`None`: shown as raw bytes).
    #[serde(rename = "decoded_as", serialize_with = "serialize_decoder")]
    pub decoder: Option<PacketDecoder>,
}

fn serialize_decoder<S: serde::Serializer>(decoder: &Option<PacketDecoder>, serializer: S) -> Result<S::Ok, S::Error> {
    serializer.serialize_some(&decoder.map(|decoder| decoder.type_name))
}

/// Client packets whose `u16` right after the header is the total length (original `input_main.cpp`: Chat, Whisper,
/// SyncPosition; `input_login.cpp`: GuildSymbolUpload).
pub const CLIENT_PACKETS_WITH_SIZE_FIELD: [u8; 4] = [client_header::CHAT, client_header::WHISPER, client_header::SYNC_POSITION, client_header::GUILD_SYMBOL_UPLOAD];

/// Every known header of `direction`, sorted by header.
pub fn packet_catalog(direction: Direction) -> Vec<PacketEntry> {
    match direction {
        Direction::ClientToGame => (0..=u8::MAX)
            .filter_map(|header| {
                let (size, name) = client_packet_info(header)?;
                let length = if CLIENT_PACKETS_WITH_SIZE_FIELD.contains(&header) { FrameLength::SizeU16 } else { FrameLength::FixedWithUnknownExtra(size) };
                Some(PacketEntry { header, name, length, decoder: client_to_game_decoder(header) })
            })
            .collect(),
        Direction::GameToClient => SERVER_PACKETS
            .iter()
            .map(|spec| {
                let length = match spec.length {
                    PacketLength::Fixed(bytes) => FrameLength::Fixed(bytes),
                    PacketLength::Dynamic => FrameLength::SizeU16,
                    PacketLength::LargeDynamic => FrameLength::SizeI32,
                };
                PacketEntry { header: spec.header, name: spec.name, length, decoder: game_to_client_decoder(spec.header) }
            })
            .collect(),
    }
}

/// Looks one header up.
pub fn find_packet(catalog: &[PacketEntry], header: u8) -> Option<&PacketEntry> {
    catalog.binary_search_by_key(&header, |entry| entry.header).ok().map(|index| &catalog[index])
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The decoder of a fixed size packet must cover exactly its length; the decoder of a sized packet must at least
    /// hold the size field. Catches a wrong header -> type join.
    fn assert_decoders_fit(direction: Direction) {
        for entry in packet_catalog(direction) {
            let Some(decoder) = entry.decoder else { continue };
            match entry.length {
                FrameLength::Fixed(bytes) | FrameLength::FixedWithUnknownExtra(bytes) => {
                    assert_eq!(decoder.wire_size, bytes, "{} ({}) decodes as {}", entry.name, entry.header, decoder.type_name)
                }
                FrameLength::SizeU16 => assert!(decoder.wire_size >= 3, "{} decodes as {}", entry.name, decoder.type_name),
                FrameLength::SizeI32 => assert!(decoder.wire_size >= 5, "{} decodes as {}", entry.name, decoder.type_name),
            }
        }
    }

    #[test]
    fn client_decoders_match_the_game_table() {
        assert_decoders_fit(Direction::ClientToGame);
    }

    #[test]
    fn server_decoders_match_the_client_table() {
        assert_decoders_fit(Direction::GameToClient);
    }

    #[test]
    fn every_client_packet_has_a_decoder() {
        // Header-only packets (`sizeof(BYTE)` in `packet_info.cpp`, e.g. Pong) have no struct and nothing to decode.
        let missing: Vec<&str> = packet_catalog(Direction::ClientToGame)
            .iter()
            .filter(|entry| entry.decoder.is_none() && entry.length != FrameLength::FixedWithUnknownExtra(1))
            .map(|entry| entry.name)
            .collect();
        assert!(missing.is_empty(), "{missing:?}");
    }

    #[test]
    fn decoders_do_not_exist_for_unknown_headers() {
        let catalog = packet_catalog(Direction::GameToClient);
        for header in 0..=u8::MAX {
            if find_packet(&catalog, header).is_none() {
                assert!(game_to_client_decoder(header).is_none(), "header {header} has a decoder but no framing entry");
            }
        }
    }

    #[test]
    fn catalogs_are_sorted_and_named() {
        for direction in [Direction::ClientToGame, Direction::GameToClient] {
            let catalog = packet_catalog(direction);
            assert!(catalog.len() > 50);
            assert!(catalog.windows(2).all(|pair| pair[0].header < pair[1].header));
            assert_eq!(find_packet(&catalog, catalog[3].header).map(|entry| entry.name), Some(catalog[3].name));
        }
        assert_eq!(Direction::from_name("server"), Some(Direction::GameToClient));
        assert_eq!(Direction::from_name("x"), None);
    }
}
