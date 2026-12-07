//! Unit tests of `src/game/src/variable_packets.rs`; compiled into that module as its `tests` child.

use super::*;

#[test]
fn size_prefixed_packets_announce_their_extra_bytes() {
    // A chat packet: header, total size 9 (little endian), type, then 5 message bytes follow.
    assert_eq!(extra_length(header::CHAT, &[header::CHAT, 9, 0, 0]), 5);
    // A whisper: the fixed part is longer, the total still counts everything.
    let mut whisper = vec![0u8; 28];
    whisper[0] = header::WHISPER;
    whisper[1..3].copy_from_slice(&40u16.to_le_bytes());
    assert_eq!(extra_length(header::WHISPER, &whisper), 12);
}

#[test]
fn a_total_shorter_than_the_fixed_part_adds_nothing() {
    assert_eq!(extra_length(header::CHAT, &[header::CHAT, 1, 0, 0]), 0);
}

#[test]
fn shop_requests_carry_a_body_that_depends_on_their_sub_header() {
    let packet = |subheader: i16| {
        let mut bytes = vec![header::SHOP];
        bytes.extend(subheader.to_le_bytes());
        bytes
    };
    assert_eq!(extra_length(header::SHOP, &packet(shop::request::END)), 0);
    assert_eq!(extra_length(header::SHOP, &packet(shop::request::BUY)), 2);
    assert_eq!(extra_length(header::SHOP, &packet(shop::request::SELL)), 1);
    assert_eq!(extra_length(header::SHOP, &packet(shop::request::SELL2)), 3);
}

#[test]
fn fixed_length_packets_have_no_extra_bytes() {
    assert_eq!(extra_length(header::MOVE, &[header::MOVE; 16]), 0);
}
