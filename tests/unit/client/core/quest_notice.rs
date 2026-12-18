//! Unit tests of `src/client/core/src/quest_notice.rs`; compiled into that module as its `tests` child.

use hyunasf_protocol::generated::headers::game_to_client as header;

use super::*;

/// A packet with the parts `flag` announces and `body` after the head.
fn packet(index: u16, category: u16, flag: u8, body: &[u8]) -> Vec<u8> {
    let mut bytes = QuestInfo { header: header::QUEST_INFO, size: (QuestInfo::WIRE_SIZE + body.len()) as u16, index, c_index: category, flag }.to_wire_bytes();
    bytes.extend_from_slice(body);
    bytes
}

/// `text` padded with NUL bytes to `width`.
fn padded(text: &str, width: usize) -> Vec<u8> {
    let mut bytes = text.as_bytes().to_vec();
    bytes.resize(width, 0);
    bytes
}

#[test]
fn a_packet_carries_only_the_parts_its_bits_announce() {
    // A quest comes onto the list with its title; nothing else is said.
    let body = [vec![1], padded("Kayıp Mektup", TITLE_BYTES)].concat();
    let notice = QuestNotice::decode(&packet(7, 2, quest_part::IS_BEGIN | quest_part::TITLE, &body)).unwrap();
    assert_eq!(notice, QuestNotice { index: 7, category: 2, is_begun: Some(true), title: Some("Kayıp Mektup".to_owned()), ..QuestNotice::default() });
    // Only the counter changes.
    let notice = QuestNotice::decode(&packet(7, 2, quest_part::COUNTER_VALUE, &12_i32.to_le_bytes())).unwrap();
    assert_eq!(notice, QuestNotice { index: 7, category: 2, counter_value: Some(12), ..QuestNotice::default() });
    // The quest leaves the list.
    assert_eq!(QuestNotice::decode(&packet(7, 2, quest_part::IS_BEGIN, &[0])).unwrap().is_begun, Some(false));
}

#[test]
fn the_parts_follow_each_other_in_the_order_of_their_bits() {
    let body = [vec![1], padded("Kurt Avı", TITLE_BYTES), padded("Kalan süre", CLOCK_NAME_BYTES), 600_i32.to_le_bytes().to_vec(), padded("Kurt", COUNTER_NAME_BYTES), (-3_i32).to_le_bytes().to_vec(), padded("scroll_open.tga", ICON_FILE_BYTES)].concat();
    let notice = QuestNotice::decode(&packet(300, 0, 0x7f, &body)).unwrap();
    let expected = QuestNotice {
        index: 300,
        category: 0,
        is_begun: Some(true),
        title: Some("Kurt Avı".to_owned()),
        clock_name: Some("Kalan süre".to_owned()),
        clock_value: Some(600),
        counter_name: Some("Kurt".to_owned()),
        counter_value: Some(-3),
        icon_file: Some("scroll_open.tga".to_owned()),
    };
    assert_eq!(notice, expected);
}

#[test]
fn a_packet_that_ends_too_early_is_refused() {
    assert!(QuestNotice::decode(&packet(1, 0, quest_part::TITLE, &[b'a'; 10])).is_err());
    assert!(QuestNotice::decode(&packet(1, 0, quest_part::CLOCK_VALUE, &[0; 3])).is_err());
    assert!(QuestNotice::decode(&[header::QUEST_INFO, 0]).is_err());
}
