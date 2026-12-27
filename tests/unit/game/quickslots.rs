//! Unit tests of `src/game/src/quickslots.rs`; compiled into that module as its `tests` child.

use super::*;

fn skill(pos: u8) -> Quickslot {
    Quickslot { kind: SLOT_TYPE_SKILL, pos }
}

#[test]
fn a_skill_put_on_the_hotbar_is_stored_and_confirmed() {
    let mut slots = vec![Quickslot::default(); QUICKSLOT_COUNT];
    let packets = set_slot(&mut slots, 3, skill(1)).expect("accepted");
    assert_eq!(packets.len(), 1);
    assert_eq!(packets[0][0], game_to_client::QUICKSLOT_ADD);
    assert_eq!(slots[3], skill(1));
    assert_eq!(login_packets(&slots).len(), 1, "only filled slots are shown at login");
}

#[test]
fn the_same_skill_in_two_slots_moves_instead_of_duplicating() {
    let mut slots = vec![Quickslot::default(); QUICKSLOT_COUNT];
    set_slot(&mut slots, 3, skill(1));
    let packets = set_slot(&mut slots, 5, skill(1)).unwrap();
    assert_eq!(packets.iter().map(|packet| packet[0]).collect::<Vec<_>>(), [game_to_client::QUICKSLOT_DEL, game_to_client::QUICKSLOT_ADD]);
    assert_eq!((slots[3].kind, slots[5].clone()), (0, skill(1)));
}

#[test]
fn bad_slots_are_refused_and_swapping_exchanges_two() {
    let mut slots = vec![Quickslot::default(); QUICKSLOT_COUNT];
    assert!(set_slot(&mut slots, 36, skill(1)).is_none(), "there are only 36 slots");
    assert!(set_slot(&mut slots, 0, Quickslot { kind: 9, pos: 1 }).is_none(), "unknown kind");
    assert!(set_slot(&mut slots, 0, Quickslot { kind: SLOT_TYPE_ITEM, pos: 200 }).is_none(), "an item cell outside the inventory");
    set_slot(&mut slots, 0, skill(1));
    assert!(swap_slots(&mut slots, 0, 1).is_some());
    assert_eq!((slots[0].kind, slots[1].clone()), (0, skill(1)));
    assert!(swap_slots(&mut slots, 0, 40).is_none());
    assert_eq!(delete_slot(&mut slots, 1).unwrap()[0], game_to_client::QUICKSLOT_DEL);
}

fn item(pos: u8) -> Quickslot {
    Quickslot { kind: SLOT_TYPE_ITEM, pos }
}

#[test]
fn a_slot_follows_its_item_to_another_cell() {
    let mut slots = vec![Quickslot::default(); QUICKSLOT_COUNT];
    set_slot(&mut slots, 0, item(12));
    set_slot(&mut slots, 1, skill(12));
    let packets = sync_moved_item(&mut slots, 12, 40);
    assert_eq!(packets.iter().map(|packet| packet[0]).collect::<Vec<_>>(), [game_to_client::QUICKSLOT_ADD]);
    // The skill with the same number is no item and stays.
    assert_eq!((slots[0].clone(), slots[1].clone()), (item(40), skill(12)));
    // Nothing points at the cell any more, and a cell no slot may point at empties the slot.
    assert!(sync_moved_item(&mut slots, 12, 41).is_empty());
    let packets = sync_moved_item(&mut slots, 40, 300);
    assert_eq!((packets.len(), packets[0][0], slots[0].kind), (1, game_to_client::QUICKSLOT_DEL, 0));
}

#[test]
fn slots_follow_items_that_took_each_others_cells() {
    let mut slots = vec![Quickslot::default(); QUICKSLOT_COUNT];
    set_slot(&mut slots, 0, item(1));
    set_slot(&mut slots, 1, item(2));
    set_slot(&mut slots, 2, item(3));
    set_slot(&mut slots, 3, item(9));
    sync_moved_items(&mut slots, &[(1, 2), (2, 3), (3, 1)]);
    assert_eq!(slots[..4], [item(2), item(3), item(1), item(9)]);
}

#[test]
fn a_slot_does_not_outlive_its_item() {
    let mut slots = vec![Quickslot::default(); QUICKSLOT_COUNT];
    set_slot(&mut slots, 0, item(1));
    set_slot(&mut slots, 4, item(2));
    set_slot(&mut slots, 5, skill(2));
    let packets = forget_empty_item_cells(&mut slots, |cell| cell == 1);
    assert_eq!(packets.iter().map(|packet| (packet[0], packet[1])).collect::<Vec<_>>(), [(game_to_client::QUICKSLOT_DEL, 4)]);
    assert_eq!((slots[0].clone(), slots[4].kind, slots[5].clone()), (item(1), 0, skill(2)));
    assert!(forget_empty_item_cells(&mut slots, |cell| cell == 1).is_empty());
}

