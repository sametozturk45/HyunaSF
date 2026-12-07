//! Unit tests of `src/db/src/item_id_range.rs`; compiled into that module as its `tests` child.

#[test]
fn own_ids_count_up_and_stop_after_the_range() {
    let ids = super::OwnItemIds::default();
    assert_eq!(ids.next_id(), None, "no range installed yet");
    ids.initialize(super::ItemIDRangeTable { min: 10, max: 12, usable_item_id_min: 11 });
    assert_eq!((ids.next_id(), ids.next_id(), ids.next_id()), (Some(11), Some(12), None));
}

use super::*;

fn range(min: u32, max: u32) -> ItemIDRangeTable {
    ItemIDRangeTable { min, max, usable_item_id_min: min }
}

#[test]
fn overlap_excludes_touching_end_points() {
    assert!(overlaps(&range(10, 20), &range(15, 25)));
    assert!(overlaps(&range(10, 20), &range(12, 18)));
    assert!(!overlaps(&range(10, 20), &range(20, 30)));
    assert!(!overlaps(&range(10, 20), &range(30, 40)));
}

#[test]
fn empty_ranges_are_not_set() {
    assert!(is_set(&range(1, 2)));
    assert!(!is_set(&ItemIDRangeTable::default()));
    assert!(!is_set(&ItemIDRangeTable { min: 1, max: 2, usable_item_id_min: 0 }));
}
