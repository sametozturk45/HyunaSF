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

#[test]
fn no_range_of_a_core_holds_an_id_of_the_tools() {
    let ranges: Vec<(u32, u32)> = core_ranges((100_000_000, 200_000_000)).collect();
    assert_eq!((ranges.first(), ranges.last()), (Some(&(10_000_001, 20_000_000)), Some(&(4_270_000_001, 4_280_000_000))));
    assert!(ranges.iter().all(|(min, max)| !touches_tool_ids(&range(*min, *max))));
    assert!(!ranges.contains(&(100_000_001, 110_000_000)), "inside the range of the db service");
    assert_eq!(ranges.len(), 427 - 10);
}

#[tokio::test]
async fn the_db_service_does_not_take_ids_of_the_tools_for_itself() {
    // The refusal comes before any query, so the pool never connects.
    let allocator = ItemIdRangeAllocator::new(MySqlPool::connect_lazy("mysql://nobody@127.0.0.1:1/none").unwrap(), String::new());
    assert!(!is_set(&allocator.build_own_range(4_200_000_000, 4_289_000_000).await.unwrap()));
}
