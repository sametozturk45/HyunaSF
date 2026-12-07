//! Unit tests of `src/game/src/quest/targets.rs`; compiled into that module as its `tests` child.

use super::*;

fn link(player_id: u32) -> PlayerLink {
    PlayerLink::new(player_id, tokio::sync::mpsc::unbounded_channel().0)
}

fn headers(packets: &[Vec<u8>]) -> Vec<u8> {
    packets.iter().map(|packet| packet[0]).collect()
}

#[test]
fn creating_the_same_target_again_replaces_it_and_deleting_a_quest_removes_all_its_targets() {
    let mut book = TargetBook::default();
    let first = book.create(link(1), "q", "a", TargetKind::Character { vid: 9 }, 1, "Talk to him", true);
    assert_eq!(headers(&first), [game_to_client::TARGET_CREATE]);
    let replaced = book.create(link(1), "q", "a", TargetKind::Character { vid: 10 }, 1, "Talk to her", true);
    assert_eq!(headers(&replaced), [game_to_client::TARGET_DELETE, game_to_client::TARGET_CREATE]);
    book.create(link(1), "q", "b", TargetKind::Position { x: 5, y: 6 }, 1, "", false);
    assert_eq!(book.len(), 2);
    assert_eq!(book.find_by_character(1, 10), Some(("q", "a")));
    assert_eq!(book.find_by_character(2, 10), None, "targets belong to their player");
    // Only the visible target tells the client about its end.
    assert_eq!(headers(&book.delete(1, "q", None)), [game_to_client::TARGET_DELETE]);
    assert!(book.is_empty());
}

#[test]
fn one_target_can_be_deleted_by_its_name() {
    let mut book = TargetBook::default();
    book.create(link(1), "q", "a", TargetKind::Position { x: 1, y: 1 }, 1, "", true);
    book.create(link(1), "q", "b", TargetKind::Position { x: 2, y: 2 }, 1, "", true);
    assert_eq!(book.delete(1, "q", Some("a")).len(), 1);
    assert_eq!(book.len(), 1);
    assert!(book.delete(1, "other quest", Some("b")).is_empty(), "another quest's target is not touched");
}
