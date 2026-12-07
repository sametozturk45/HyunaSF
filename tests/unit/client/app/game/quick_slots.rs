//! Unit tests of `src/client/app/src/game/quick_slots.rs`; compiled into that module as its `tests` child.

use super::*;

const POTION: QuickSlotContent = QuickSlotContent::Item { cell: 12 };
const SKILL: QuickSlotContent = QuickSlotContent::Skill { skill_slot: 1 };

#[test]
fn a_slot_of_a_page_is_a_position_of_the_servers_table() {
    assert_eq!((position_of(0, 0), position_of(0, 7), position_of(1, 0), position_of(3, 7)), (Some(0), Some(7), Some(8), Some(31)));
    assert_eq!((position_of(0, 8), position_of(4, 0)), (None, None), "no such slot, no such page");
}

#[test]
fn pages_go_around_at_both_ends() {
    assert_eq!((page_after(0, 1), page_after(3, 1), page_after(0, -1), page_after(2, -1)), (1, 0, 3, 1));
}

#[test]
fn the_table_follows_what_the_server_says() {
    let mut table = QuickSlotTable::default();
    assert_eq!((table.content(0), table.first_empty_slot_of_page(0)), (None, Some(0)));
    assert!(table.set(0, Some(POTION)) && table.set(9, Some(SKILL)));
    assert!(!table.set(0, Some(POTION)), "told the same again: nothing changed");
    assert_eq!((table.content(0), table.content(9), table.content(1)), (Some(POTION), Some(SKILL), None));
    assert_eq!((table.first_empty_slot_of_page(0), table.first_empty_slot_of_page(1)), (Some(1), Some(0)));
    assert!(table.swap(0, 9));
    assert_eq!((table.content(0), table.content(9)), (Some(SKILL), Some(POTION)));
    assert!(table.swap(9, 20), "an empty slot changes places like any other");
    assert_eq!((table.content(9), table.content(20)), (None, Some(POTION)));
    assert!(table.set(20, None));
    assert_eq!(table.content(20), None);
}

#[test]
fn positions_the_bar_does_not_reach_are_ignored() {
    let mut table = QuickSlotTable::default();
    // The server's table has four slots more than the bar shows.
    assert!(!table.set(32, Some(POTION)) && !table.swap(0, 35) && !table.swap(200, 1));
    assert_eq!((table.content(32), table.content(255)), (None, None));
    assert_eq!(table, QuickSlotTable::default());
}

#[test]
fn a_full_page_has_no_empty_slot() {
    let mut table = QuickSlotTable::default();
    for slot_of_page in 0..QUICK_SLOTS_PER_PAGE {
        table.set(position_of(2, slot_of_page).unwrap(), Some(QuickSlotContent::Item { cell: slot_of_page as u8 }));
    }
    assert_eq!((table.first_empty_slot_of_page(2), table.first_empty_slot_of_page(3), table.first_empty_slot_of_page(9)), (None, Some(0), None));
}
