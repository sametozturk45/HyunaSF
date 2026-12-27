//! Unit tests of `src/shared/protocol/src/carried_cells.rs`; compiled into that module as its `tests` child.

use super::*;

#[test]
fn the_costume_pages_stay_where_costumes_are_stored_already() {
    assert_eq!((INVENTORY_COSTUME_START, INVENTORY_COSTUME_END), (1170, 1350));
    assert_eq!(INVENTORY_COSTUME_START % INVENTORY_PAGE_SIZE, 0, "they start on a full page");
}

#[test]
fn worn_cells_and_the_gap_behind_them_are_not_carried() {
    for carried in [0, 179, 1079, 1170, 1349] {
        assert!(is_carried_cell(carried), "cell {carried}");
    }
    for other in [1080, 1157, 1158, 1169, 1350, u16::MAX] {
        assert!(!is_carried_cell(other), "cell {other}");
    }
    assert_eq!(WORN_CELLS, 1080..1158);
}
