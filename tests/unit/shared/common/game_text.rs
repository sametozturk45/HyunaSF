//! Unit tests of `src/shared/common/src/game_text.rs`; compiled into that module as its `tests` child.

use super::*;

#[test]
fn turkish_letters_survive_both_ways() {
    assert_eq!(encode("ğüşıöç İ").unwrap(), [0xf0, 0xfc, 0xfe, 0xfd, 0xf6, 0xe7, b' ', 0xdd]);
    assert_eq!(decode(&encode("ĞÜŞİÖÇ ığ").unwrap()), "ĞÜŞİÖÇ ığ");
}

#[test]
fn a_text_the_client_cannot_show_is_refused() {
    assert_eq!(encode("merhaba 日本"), None);
}

#[test]
fn every_byte_can_be_read() {
    let all: Vec<u8> = (0..=u8::MAX).collect();
    assert_eq!(decode(&all).chars().count(), 256);
}
