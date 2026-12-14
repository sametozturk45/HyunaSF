//! Cuts a byte stream of one direction into packets and decodes each one (`packet-dump`).
//!
//! The stream is the plain (decrypted) bytes as the game's packet handlers see them: header byte first. Framing follows
//! [`FrameLength`]; decoding uses the generated struct of the header ([`super::decoders`]) and splits its `Debug` text
//! into fields ([`super::debug_fields`]). Bytes after the struct (the text of a chat packet, the items of a shop) are
//! kept as `extra` hex. Problems end the walk with a record that says why (unknown header, cut off packet, bad size),
//! because after such a point the following packet boundaries are guesses. Pure logic.

use serde::Serialize;

use super::catalog::{FrameLength, PacketEntry, find_packet};
use super::debug_fields::{DebugField, split_debug_fields};
use super::hex_text::format_hex;

/// What happened to one packet (or to the rest of the stream).
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum RecordStatus {
    /// Framed and, if a decoder exists, decoded.
    Complete,
    /// The stream ends inside this packet.
    Truncated { needed: usize, available: usize },
    /// The header is not in the table; the rest of the stream is left unframed.
    UnknownHeader,
    /// The size field is impossible (smaller than its own prefix).
    InvalidSize { announced: i64 },
}

/// One packet of the dump.
#[derive(Debug, Clone, Serialize)]
pub struct PacketRecord {
    /// Byte offset of the header in the input.
    pub offset: usize,
    pub header: u8,
    /// Table name (`None` for an unknown header).
    pub name: Option<&'static str>,
    pub status: RecordStatus,
    /// Generated type used for decoding.
    pub decoded_as: Option<&'static str>,
    pub fields: Vec<DebugField>,
    /// Bytes after the decoded struct, as hex (empty when none).
    pub extra: String,
    /// All bytes of the record, as hex.
    pub raw: String,
    /// Explanations (decode error, framing hints).
    pub notes: Vec<String>,
}

impl PacketRecord {
    fn new(offset: usize, header: u8, entry: Option<&PacketEntry>, status: RecordStatus, bytes: &[u8]) -> Self {
        Self { offset, header, name: entry.map(|entry| entry.name), status, decoded_as: None, fields: Vec::new(), extra: String::new(), raw: format_hex(bytes), notes: Vec::new() }
    }
}

/// How to cut the input.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum FramingMode {
    /// Follow the length rules packet after packet.
    #[default]
    Stream,
    /// The whole input is one packet: everything after the struct is its extra data. Needed for client packets whose
    /// extra length depends on their content ([`FrameLength::FixedWithUnknownExtra`]).
    SinglePacket,
}

/// Reads a little endian length field; `None` when the bytes are missing.
fn read_size(bytes: &[u8], width: usize) -> Option<i64> {
    let field = bytes.get(1..1 + width)?;
    Some(match width {
        2 => i64::from(u16::from_le_bytes([field[0], field[1]])),
        _ => i64::from(i32::from_le_bytes([field[0], field[1], field[2], field[3]])),
    })
}

/// Length of the packet that starts at `remaining[0]`, or the record that explains why it cannot be cut.
fn frame_length(remaining: &[u8], entry: &PacketEntry, mode: FramingMode) -> Result<usize, RecordStatus> {
    let available = remaining.len();
    let (needed, announced) = match entry.length {
        FrameLength::Fixed(bytes) | FrameLength::FixedWithUnknownExtra(bytes) => (bytes, None),
        FrameLength::SizeU16 | FrameLength::SizeI32 => {
            let width = if entry.length == FrameLength::SizeU16 { 2 } else { 4 };
            let prefix = 1 + width;
            let Some(size) = read_size(remaining, width) else { return Err(RecordStatus::Truncated { needed: prefix, available }) };
            if size < prefix as i64 {
                return Err(RecordStatus::InvalidSize { announced: size });
            }
            (size as usize, Some(size))
        }
    };
    if available < needed {
        return Err(RecordStatus::Truncated { needed, available });
    }
    let whole_input = mode == FramingMode::SinglePacket && announced.is_none();
    Ok(if whole_input { available } else { needed })
}

/// Decodes `frame` into `record` with the entry's decoder (if any).
fn decode_into(record: &mut PacketRecord, frame: &[u8], entry: &PacketEntry) {
    let Some(decoder) = entry.decoder else {
        record.notes.push("bu başlık için çözücü yok: ham bayt".to_string());
        return;
    };
    record.decoded_as = Some(decoder.type_name);
    if frame.len() < decoder.wire_size {
        record.notes.push(format!("{} {} bayt ister, paket {} bayt", decoder.type_name, decoder.wire_size, frame.len()));
        return;
    }
    match decoder.decode(frame) {
        Ok(text) => match split_debug_fields(&text) {
            Some(fields) => record.fields = fields,
            None => record.fields = vec![DebugField { name: "değer".to_string(), value: text }],
        },
        Err(error) => record.notes.push(format!("çözülemedi: {error:?}")),
    }
    record.extra = format_hex(&frame[decoder.wire_size..]);
}

/// Cuts and decodes `bytes` with `catalog` (sorted by header, see [`super::catalog::packet_catalog`]).
pub fn dump_packets(bytes: &[u8], catalog: &[PacketEntry], mode: FramingMode) -> Vec<PacketRecord> {
    let mut records = Vec::new();
    let mut offset = 0;
    let mut previous_may_have_extra: Option<&'static str> = None;
    while offset < bytes.len() {
        let remaining = &bytes[offset..];
        let header = remaining[0];
        let Some(entry) = find_packet(catalog, header) else {
            let mut record = PacketRecord::new(offset, header, None, RecordStatus::UnknownHeader, remaining);
            if let Some(previous) = previous_may_have_extra {
                record.notes.push(format!("önceki paket ({previous}) içeriğine bağlı ek veri taşıyabilir; tek paketse --single deneyin"));
            }
            records.push(record);
            break;
        };
        match frame_length(remaining, entry, mode) {
            Ok(length) => {
                let frame = &remaining[..length];
                let mut record = PacketRecord::new(offset, header, Some(entry), RecordStatus::Complete, frame);
                decode_into(&mut record, frame, entry);
                records.push(record);
                previous_may_have_extra = matches!(entry.length, FrameLength::FixedWithUnknownExtra(_)).then_some(entry.name);
                offset += length;
            }
            Err(status) => {
                records.push(PacketRecord::new(offset, header, Some(entry), status, remaining));
                break;
            }
        }
    }
    records
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::packets::catalog::{Direction, packet_catalog};
    use hyunasf_protocol::generated::headers::{client_to_game as client_header, game_to_client as server_header};
    use hyunasf_protocol::generated::{client_to_game, game_to_client};
    use hyunasf_protocol::wire::{FixedCString, WireCodec};

    fn field<'a>(record: &'a PacketRecord, name: &str) -> &'a str {
        &record.fields.iter().find(|field| field.name == name).unwrap_or_else(|| panic!("no field {name} in {:?}", record.fields)).value
    }

    #[test]
    fn decodes_a_fixed_server_packet_field_by_field() {
        let packet = game_to_client::CharacterDelete { header: server_header::CHARACTER_DEL, id: 1234 };
        let records = dump_packets(&packet.to_wire_bytes(), &packet_catalog(Direction::GameToClient), FramingMode::Stream);
        assert_eq!(records.len(), 1);
        assert_eq!(records[0].status, RecordStatus::Complete);
        assert_eq!(records[0].decoded_as, Some("game_to_client::CharacterDelete"));
        assert_eq!(field(&records[0], "id"), "1234");
        assert!(records[0].extra.is_empty());
    }

    #[test]
    fn cuts_a_stream_with_a_sized_packet_and_keeps_its_extra_bytes() {
        let catalog = packet_catalog(Direction::ClientToGame);
        let text = b"hello";
        let chat = client_to_game::Chat { header: client_header::CHAT, size: (<client_to_game::Chat as WireCodec>::WIRE_SIZE + text.len()) as u16, ..Default::default() };
        let mut stream = chat.to_wire_bytes();
        stream.extend_from_slice(text);
        let login = client_to_game::Login { header: client_header::LOGIN, login: FixedCString::from_text("admin"), ..Default::default() };
        stream.extend(login.to_wire_bytes());

        let records = dump_packets(&stream, &catalog, FramingMode::Stream);
        assert_eq!(records.len(), 2, "{records:#?}");
        assert_eq!(records[0].extra, format_hex(text));
        assert_eq!(records[1].offset, chat.size as usize);
        assert_eq!(field(&records[1], "login"), "\"admin\"");
    }

    #[test]
    fn reports_cut_off_and_unknown_packets() {
        let catalog = packet_catalog(Direction::GameToClient);
        let packet = game_to_client::CharacterDelete { header: server_header::CHARACTER_DEL, id: 1 }.to_wire_bytes();
        let records = dump_packets(&packet[..3], &catalog, FramingMode::Stream);
        assert_eq!(records[0].status, RecordStatus::Truncated { needed: packet.len(), available: 3 });

        let unknown = (0..=u8::MAX).find(|header| find_packet(&catalog, *header).is_none()).unwrap();
        let mut stream = packet.clone();
        stream.extend([unknown, 1, 2]);
        let records = dump_packets(&stream, &catalog, FramingMode::Stream);
        assert_eq!(records.len(), 2);
        assert_eq!(records[1].status, RecordStatus::UnknownHeader);
        assert_eq!(records[1].raw, format_hex(&[unknown, 1, 2]));
    }

    #[test]
    fn rejects_impossible_size_fields() {
        let records = dump_packets(&[server_header::CHAT, 1, 0], &packet_catalog(Direction::GameToClient), FramingMode::Stream);
        assert_eq!(records[0].status, RecordStatus::InvalidSize { announced: 1 });
    }

    /// Every registered decoder must turn a zero filled packet of its own size into named fields, so a header -> type
    /// join that compiles but cannot decode (or prints a non struct shape) is caught.
    #[test]
    fn every_decoder_decodes_a_zero_packet_into_fields() {
        for direction in [Direction::ClientToGame, Direction::GameToClient] {
            let catalog = packet_catalog(direction);
            for entry in catalog.iter().filter(|entry| entry.decoder.is_some()) {
                let decoder = entry.decoder.unwrap();
                let mut bytes = vec![0u8; decoder.wire_size];
                bytes[0] = entry.header;
                // Sized packets announce their own length right after the header.
                match entry.length {
                    FrameLength::SizeU16 => bytes[1..3].copy_from_slice(&(decoder.wire_size as u16).to_le_bytes()),
                    FrameLength::SizeI32 => bytes[1..5].copy_from_slice(&(decoder.wire_size as i32).to_le_bytes()),
                    _ => {}
                }
                let records = dump_packets(&bytes, &catalog, FramingMode::SinglePacket);
                assert_eq!(records.len(), 1, "{}", entry.name);
                assert_eq!(records[0].status, RecordStatus::Complete, "{}", entry.name);
                assert!(records[0].notes.is_empty(), "{}: {:?}", entry.name, records[0].notes);
                assert!(records[0].fields.len() > 1 || decoder.wire_size == 1, "{}: {:?}", entry.name, records[0].fields);
                assert!(records[0].fields[0].name.contains("header"), "{}: {:?}", entry.name, records[0].fields);
            }
        }
    }

    #[test]
    fn single_packet_mode_keeps_unknown_extra_bytes() {
        let catalog = packet_catalog(Direction::ClientToGame);
        let entry = catalog.iter().find(|entry| matches!(entry.length, FrameLength::FixedWithUnknownExtra(_)) && entry.decoder.is_some()).unwrap();
        let FrameLength::FixedWithUnknownExtra(size) = entry.length else { unreachable!() };
        let mut bytes = vec![0u8; size + 2];
        bytes[0] = entry.header;
        bytes[size] = 0xab;
        bytes[size + 1] = 0xcd;
        let records = dump_packets(&bytes, &catalog, FramingMode::SinglePacket);
        assert_eq!(records.len(), 1);
        assert_eq!(records[0].extra, "ab cd");
    }
}
