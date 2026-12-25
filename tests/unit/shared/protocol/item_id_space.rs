//! Unit tests of `src/shared/protocol/src/item_id_space.rs`; compiled into that module as its `tests` child.

use super::*;

fn range(min: u32, max: u32) -> ItemIDRangeTable {
    ItemIDRangeTable { min, max, usable_item_id_min: min }
}

#[test]
fn the_ids_of_the_tools_are_the_ones_the_tools_were_built_with() {
    // Items with these ids are in databases already: moving the range would let a server give them out again.
    assert_eq!((*TOOL_ITEM_IDS.start(), *TOOL_ITEM_IDS.end()), (4_280_000_001, 4_289_999_999));
    assert!(*TOOL_ITEM_IDS.end() < MAX_ITEM_ID);
}

#[test]
fn a_range_touches_the_tools_when_it_shares_a_single_id_with_them() {
    assert!(!touches_tool_ids(&range(4_270_000_001, 4_280_000_000)), "the last range of the cores ends right before");
    assert!(touches_tool_ids(&range(4_270_000_001, 4_280_000_001)));
    assert!(touches_tool_ids(&range(4_285_000_000, 4_285_000_001)), "inside");
    assert!(touches_tool_ids(&range(1, u32::MAX)), "around");
    assert!(touches_tool_ids(&range(4_289_999_999, 4_290_000_000)));
    assert!(!touches_tool_ids(&range(4_290_000_000, 4_290_000_001)));
}
