//! Unit tests of `src/db/src/storage_grid.rs`; compiled into that module as its `tests` child.

use super::*;

#[test]
fn blank_search_is_row_major_and_respects_item_height() {
    let mut grid = OccupancyGrid::for_storage(1);
    assert_eq!(grid.find_blank(1, 3), Some(0));
    assert!(grid.put(0, 1, 3));
    // Column 0 is blocked for three rows; the next free cell is column 1 of the first row.
    assert_eq!(grid.find_blank(1, 1), Some(1));
    assert!(!grid.put(5, 1, 1), "overlapping placement is refused");
}

#[test]
fn blocks_never_cross_the_bottom_edge() {
    let mut grid = OccupancyGrid::new(5, 2);
    assert!(!grid.put(5, 1, 2));
    assert_eq!(grid.find_blank(1, 3), None);
    assert!(grid.put(9, 1, 1));
    assert!(!grid.put(10, 1, 1), "position past the end is refused instead of panicking");
}

#[test]
fn a_full_grid_has_no_blank() {
    let mut grid = OccupancyGrid::new(5, 1);
    for position in 0..5 {
        assert!(grid.put(position, 1, 1));
    }
    assert_eq!(grid.find_blank(1, 1), None);
}
