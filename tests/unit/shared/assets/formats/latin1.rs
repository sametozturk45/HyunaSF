//! Unit tests of `src/shared/assets/src/formats/latin1.rs`; compiled into that module as its `tests` child.

use super::*;

#[test]
fn every_byte_round_trips() {
    let bytes: Vec<u8> = (0..=255).collect();
    assert_eq!(encode_latin1(&decode_latin1(&bytes)).unwrap(), bytes);
}

#[test]
fn wide_characters_are_rejected() {
    assert_eq!(encode_latin1("aş"), Err('ş'));
    assert_eq!(encode_latin1("é").unwrap(), [0xe9]);
}
