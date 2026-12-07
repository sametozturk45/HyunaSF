//! Unit tests of `src/shared/assets/src/formats/crc32.rs`; compiled into that module as its `tests` child.

use super::*;

#[test]
fn known_values() {
    assert_eq!(crc32(b""), 0);
    assert_eq!(crc32(b"123456789"), 0xCBF4_3926);
    assert_eq!(crc32(b"The quick brown fox jumps over the lazy dog"), 0x414F_A339);
}
