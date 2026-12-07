//! Unit tests of `src/shared/protocol/src/db_frame.rs`; compiled into that module as its `tests` child.

use super::*;

#[test]
fn encodes_to_expected_golden_bytes() {
    let mut buffer = BytesMut::new();
    let frame = DbFrame { header: 3, handle: 0x0102_0304, payload: Bytes::from_static(&[0xAA, 0xBB]) };
    DbFrameCodec.encode(frame, &mut buffer).unwrap();
    assert_eq!(&buffer[..], &[3, 4, 3, 2, 1, 2, 0, 0, 0, 0xAA, 0xBB]);
}

#[test]
fn round_trips_and_waits_for_partial_frames() {
    let mut encoded = BytesMut::new();
    let frame = DbFrame { header: 9, handle: 7, payload: Bytes::from_static(b"hello") };
    DbFrameCodec.encode(frame.clone(), &mut encoded).unwrap();

    let mut partial = BytesMut::from(&encoded[..encoded.len() - 1]);
    assert!(DbFrameCodec.decode(&mut partial).unwrap().is_none());
    partial.extend_from_slice(&encoded[encoded.len() - 1..]);
    assert_eq!(DbFrameCodec.decode(&mut partial).unwrap(), Some(frame));
    assert!(partial.is_empty());
}

#[test]
fn rejects_oversized_payload_length() {
    let mut hostile = BytesMut::from(&[1u8, 0, 0, 0, 0, 0xFF, 0xFF, 0xFF, 0xFF][..]);
    assert!(matches!(DbFrameCodec.decode(&mut hostile), Err(DbFrameError::PayloadTooLarge(_))));
}
