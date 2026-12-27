//! Unit tests of `src/game/src/inventory_sorting.rs`; compiled into that module as its `tests` child.

use super::*;

fn item(kind: u8, sub_type: u8, vnum: u32, size: u8, cell: u16) -> SortedItem {
    SortedItem { kind, sub_type, vnum, size, cell }
}

#[test]
fn items_are_ordered_by_type_then_sub_type_then_vnum_then_old_place() {
    let items = [item(3, 0, 27001, 1, 0), item(1, 2, 50, 1, 7), item(1, 0, 19, 1, 9), item(1, 0, 11, 1, 12), item(1, 0, 11, 1, 10)];
    assert_eq!(arrange(&items, 0..NORMAL_CELL_COUNT, &[]).unwrap(), [(10, 0), (12, 1), (9, 2), (7, 3), (0, 4)]);
}

#[test]
fn small_items_fill_the_gaps_the_tall_ones_leave() {
    let items = [item(1, 0, 10, 3, 30), item(3, 0, 27001, 1, 1), item(3, 0, 27002, 1, 2), item(3, 0, 27003, 1, 3), item(3, 0, 27004, 1, 4), item(3, 0, 27005, 1, 20)];
    let places = arrange(&items, 0..NORMAL_CELL_COUNT, &[]).unwrap();
    assert_eq!(places, [(30, 0), (1, 1), (2, 2), (3, 3), (4, 4), (20, 6)], "cell 5 is the second row of the tall item");
}

#[test]
fn an_item_does_not_reach_over_the_end_of_its_page() {
    let taken: Vec<u16> = (0..40).collect();
    assert_eq!(arrange(&[item(1, 0, 10, 2, 100)], 0..NORMAL_CELL_COUNT, &taken).unwrap(), [(100, 45)]);
}

#[test]
fn cells_taken_by_something_else_are_left_out() {
    assert_eq!(arrange(&[item(1, 0, 10, 2, 100)], 0..NORMAL_CELL_COUNT, &[0, 6]).unwrap(), [(100, 2)]);
}

#[test]
fn the_tallest_go_first_when_the_order_by_type_leaves_them_no_room() {
    // One page of nine rows. By type the forty small ones would come first and leave only the last row.
    let mut items: Vec<_> = (0..40).map(|cell| item(1, 0, 10, 1, cell)).collect();
    items.push(item(2, 0, 20, 3, 100));
    let places = arrange(&items, 180..225, &[]).unwrap();
    assert_eq!(places[0], (100, 180));
    assert_eq!(places.len(), 41);
}

#[test]
fn nothing_is_arranged_when_something_would_stay_outside() {
    let taken: Vec<u16> = (1..NORMAL_CELL_COUNT).collect();
    assert_eq!(arrange(&[item(1, 0, 10, 1, 0), item(1, 0, 11, 1, 1)], 0..NORMAL_CELL_COUNT, &taken), None);
}

#[test]
fn the_types_of_the_command_name_the_pages_of_the_original() {
    let starts: Vec<_> = (0..=7).map(|inventory_type| cells_of_type(inventory_type).start).collect();
    assert_eq!(starts, [0, 180, 360, 540, 720, 900, 1170, 0]);
    assert_eq!(cells_of_type(0), 0..180);
}
