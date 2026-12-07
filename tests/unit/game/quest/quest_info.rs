//! Unit tests of `src/game/src/quest/quest_info.rs`; compiled into that module as its `tests` child.

use super::*;

#[test]
fn only_the_changed_parts_are_sent_once() {
    let mut quest = QuestPresentation::default();
    assert!(quest.take_packet(3, 0).is_none());
    quest.begin();
    quest.set_title("Fishing");
    quest.begin(); // already begun: no second bit
    let packet = quest.take_packet(3, 2).expect("something changed");
    let header_size = <QuestInfo as WireCodec>::WIRE_SIZE;
    assert_eq!(packet.len(), header_size + 1 + TITLE_BYTES);
    assert_eq!(u16::from_le_bytes([packet[1], packet[2]]) as usize, packet.len());
    assert_eq!(packet[header_size - 1], SEND_IS_BEGIN | SEND_TITLE);
    assert_eq!(packet[header_size], 1, "the quest is begun");
    assert_eq!(&packet[header_size + 1..header_size + 8], b"Fishing");
    assert!(quest.take_packet(3, 2).is_none(), "nothing changed since");
}

#[test]
fn finishing_a_quest_that_never_began_sends_nothing() {
    let mut quest = QuestPresentation::default();
    quest.finish();
    assert!(quest.take_packet(1, 0).is_none());
    quest.begin();
    quest.take_packet(1, 0);
    quest.finish();
    let packet = quest.take_packet(1, 0).unwrap();
    assert_eq!(*packet.last().unwrap(), 0, "no longer on the list");
}
