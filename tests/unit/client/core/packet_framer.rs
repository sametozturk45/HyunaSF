//! Unit tests of `src/client/core/src/packet_framer.rs`; compiled into that module as its `tests` child.

use hyunasf_protocol::battle_codes::FLY_HP_SMALL;
use hyunasf_protocol::generated::game_to_client::{CreateFly, Whisper};
use hyunasf_protocol::generated::headers::game_to_client as header;
use hyunasf_protocol::wire::{FixedCString, WireCodec};

use crate::events::{ServerEvent, decode_server_packet};

use super::*;

#[test]
fn fixed_packets_are_cut_once_complete() {
    let mut buffer = BytesMut::from(&[253u8][..]); // PHASE needs 2 bytes
    assert_eq!(take_packet(&mut buffer).unwrap(), None);
    buffer.extend_from_slice(&[7, 253, 8]);
    assert_eq!(take_packet(&mut buffer).unwrap().unwrap().as_ref(), &[253, 7]);
    assert_eq!(take_packet(&mut buffer).unwrap().unwrap().as_ref(), &[253, 8]);
    assert!(buffer.is_empty());
}

#[test]
fn dynamic_packets_use_their_announced_length() {
    // CHAT (header 4): header, u16 total length = 6, then 3 payload bytes.
    let mut buffer = BytesMut::from(&[4u8, 6, 0, 1, 2][..]);
    assert_eq!(take_packet(&mut buffer).unwrap(), None);
    buffer.extend_from_slice(&[3, 253, 1]);
    assert_eq!(take_packet(&mut buffer).unwrap().unwrap().as_ref(), &[4, 6, 0, 1, 2, 3]);
    assert_eq!(take_packet(&mut buffer).unwrap().unwrap().as_ref(), &[253, 1]);
}

#[test]
fn large_dynamic_packets_use_a_32_bit_length() {
    let mut buffer = BytesMut::from(&[139u8, 8, 0, 0, 0, 9, 9][..]);
    assert_eq!(take_packet(&mut buffer).unwrap(), None);
    buffer.extend_from_slice(&[9]);
    assert_eq!(take_packet(&mut buffer).unwrap().unwrap().len(), 8);
}

#[test]
fn zero_padding_is_skipped_and_unknown_headers_fail() {
    let mut buffer = BytesMut::from(&[0u8, 0, 253, 1][..]);
    assert_eq!(take_packet(&mut buffer).unwrap().unwrap().as_ref(), &[253, 1]);
    let mut unknown = BytesMut::from(&[200u8, 1][..]); // 200 = ROULETTE, not a framed packet
    assert!(matches!(take_packet(&mut unknown), Err(ClientError::UnknownHeader(200))));
}

#[test]
fn nonsensical_dynamic_lengths_are_refused() {
    let mut buffer = BytesMut::from(&[4u8, 1, 0][..]); // announces 1 byte: shorter than its own prefix
    assert!(matches!(take_packet(&mut buffer), Err(ClientError::InvalidPacketLength { header: 4, length: 1 })));
}

#[test]
fn a_flying_light_leaves_the_stream_intact() {
    let fly = CreateFly { header: header::CREATE_FLY, kind: FLY_HP_SMALL, start_vid: 7, end_vid: 1 }.to_wire_bytes();
    let mut buffer = BytesMut::from(&fly[..]);
    buffer.extend_from_slice(&fly);
    buffer.extend_from_slice(&[253, 3]);
    for _ in 0..2 {
        let packet = take_packet(&mut buffer).unwrap().unwrap();
        assert_eq!(decode_server_packet(packet).unwrap(), ServerEvent::FlightSent { kind: FLY_HP_SMALL, start_vid: 7, end_vid: 1 });
    }
    assert_eq!(decode_server_packet(take_packet(&mut buffer).unwrap().unwrap()).unwrap(), ServerEvent::PhaseChanged(3));
    assert!(buffer.is_empty());
}

/// The text behind a whisper once was read as packets of its own.
#[test]
fn a_whisper_is_cut_with_its_text() {
    let mut whisper = Whisper { header: header::WHISPER, size: Whisper::WIRE_SIZE as u16 + 5, name_from: FixedCString::from_text("Cabbar"), ..Default::default() }.to_wire_bytes();
    whisper.extend_from_slice(b"hello");
    let mut buffer = BytesMut::from(&[whisper.as_slice(), &[253, 7]].concat()[..]);
    let ServerEvent::Whispered(notice) = decode_server_packet(take_packet(&mut buffer).unwrap().unwrap()).unwrap() else { panic!("not a whisper") };
    assert_eq!((notice.partner_name.as_str(), notice.text.as_slice()), ("Cabbar", &b"hello"[..]));
    assert_eq!(take_packet(&mut buffer).unwrap().unwrap().as_ref(), &[253, 7]);
}
