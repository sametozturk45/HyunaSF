//! Unit tests of `src/shared/assets/src/formats/tiny_encryption.rs`; compiled into that module as its `tests` child.

use super::*;

const TEST_KEY: Key = [1, 2, 3, 4];

#[test]
fn decrypt_reverses_encrypt() {
    let plain: Vec<u8> = (0u8..32).collect();
    let mut data = plain.clone();
    encrypt_in_place(&mut data, &TEST_KEY);
    assert_ne!(data, plain);
    decrypt_in_place(&mut data, &TEST_KEY);
    assert_eq!(data, plain);
}

#[test]
fn known_vector() {
    // XTEA reference vector (all zero key and block), words little endian as the client stores them.
    let mut data = [0u8; 8];
    encrypt_in_place(&mut data, &[0; 4]);
    assert_eq!(data, [0xD8, 0xD4, 0xE9, 0xDE, 0xD9, 0x1E, 0x13, 0xF7]);
}

#[test]
fn padding() {
    assert_eq!(padded_size(0), 0);
    assert_eq!(padded_size(1), 8);
    assert_eq!(padded_size(16), 16);
}
