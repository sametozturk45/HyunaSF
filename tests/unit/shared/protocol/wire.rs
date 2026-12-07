//! Unit tests of `src/shared/protocol/src/wire.rs`; compiled into that module as its `tests` child.

use super::*;

#[test]
fn integers_are_little_endian() {
    assert_eq!(0x0102_0304u32.to_wire_bytes(), vec![4, 3, 2, 1]);
    assert_eq!((-2i16).to_wire_bytes(), vec![0xFE, 0xFF]);
}

#[test]
fn decode_reports_truncated_input() {
    let mut input: &[u8] = &[1, 2];
    assert_eq!(u32::decode(&mut input), Err(WireError::InsufficientBytes { needed: 4, available: 2 }));
}

#[test]
fn fixed_c_string_truncates_and_terminates() {
    let name = FixedCString::<4>::from_text("abcdef");
    assert_eq!(name.as_bytes(), b"abc");
    assert_eq!(name.to_wire_bytes(), vec![b'a', b'b', b'c', 0]);
}

#[test]
fn fixed_c_string_keeps_raw_bytes_untouched() {
    let latin1_name = [b'S', 0xE9, b'r', b'a'];
    let name = FixedCString::<8>::from_bytes(&latin1_name);
    assert_eq!(name.as_bytes(), &latin1_name);
    assert_eq!(FixedCString::<3>::from_bytes(&latin1_name).as_bytes(), &latin1_name[..2]);
}

#[test]
fn arrays_round_trip() {
    let original: [u16; 3] = [1, 2, 0xABCD];
    let bytes = original.to_wire_bytes();
    assert_eq!(bytes.len(), <[u16; 3]>::WIRE_SIZE);
    assert_eq!(<[u16; 3]>::decode(&mut &bytes[..]).unwrap(), original);
}
