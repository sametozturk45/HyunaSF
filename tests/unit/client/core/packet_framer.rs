//! Unit tests of `src/client/core/src/packet_framer.rs`; compiled into that module as its `tests` child.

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
