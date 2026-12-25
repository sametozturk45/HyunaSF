//! Unit tests of `src/game/src/item_ids.rs`; compiled into that module as its `tests` child.

use super::*;

#[test]
fn ids_come_from_the_usable_start_of_the_range_in_order_until_it_is_used_up() {
    let ids = ItemIdAllocator::default();
    assert_eq!(ids.allocate(), None, "no range yet");
    ids.set_range(&ItemIDRangeTable { min: 100, max: 102, usable_item_id_min: 101 });
    assert_eq!([ids.allocate(), ids.allocate(), ids.allocate()], [Some(101), Some(102), None]);
}

#[test]
fn a_second_range_does_not_reset_the_counter() {
    let ids = ItemIdAllocator::default();
    let range = ItemIDRangeTable { min: 1, max: 10, usable_item_id_min: 1 };
    ids.set_range(&range);
    ids.allocate();
    ids.set_range(&range);
    assert_eq!(ids.allocate(), Some(2));
}

#[test]
fn a_range_with_ids_of_the_tools_is_never_used() {
    let ids = ItemIdAllocator::default();
    ids.set_range(&ItemIDRangeTable { min: 4_270_000_001, max: 4_280_000_001, usable_item_id_min: 4_270_000_001 });
    assert_eq!(ids.allocate(), None);
}
