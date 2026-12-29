//! Unit tests of `src/client/core/src/chest.rs`; compiled into that module as its `tests` child.

use super::*;

/// The answer about chest 50187 with these entries: page (from 1), cell, item, count.
fn answer(entries: &[(u8, u8, u32, u8)]) -> Vec<u8> {
    let size = 7 + 7 * entries.len() as u16;
    let mut bytes = ChestDropInfo { header: 222, size, chest_vnum: 50_187 }.to_wire_bytes();
    for (page_index, slot_index, item_vnum, item_count) in entries.iter().copied() {
        bytes.extend(ChestDropInfoTable { page_index, slot_index, item_vnum, item_count }.to_wire_bytes());
    }
    bytes
}

#[test]
fn the_contents_name_page_cell_item_and_count() {
    let contents = ChestContents::decode(&answer(&[(1, 0, 27_001, 200), (5, 74, 11, 1)])).unwrap();
    assert_eq!(contents, ChestContents { chest_vnum: 50_187, items: vec![ChestItem { page: 0, cell: 0, vnum: 27_001, count: 200 }, ChestItem { page: 4, cell: 74, vnum: 11, count: 1 }] });
    assert_eq!(ChestContents::decode(&answer(&[])).unwrap(), ChestContents { chest_vnum: 50_187, items: vec![] });
}

#[test]
fn places_the_window_does_not_have_are_left_out_and_a_cut_packet_is_an_error() {
    assert_eq!(ChestContents::decode(&answer(&[(0, 0, 1, 1), (6, 0, 1, 1), (1, 75, 1, 1)])).unwrap().items, []);
    let whole = answer(&[(1, 0, 27_001, 2)]);
    for length in [3, 6, 8, whole.len() - 1] {
        assert!(ChestContents::decode(&whole[..length]).is_err(), "{length} bytes");
    }
}

#[test]
fn requests_name_the_cell_and_how_many_are_opened() {
    assert_eq!(ChestRequest::LookInto { cell: 0x0102 }.to_wire_bytes(), [222, 2, 1]);
    assert_eq!(ChestRequest::Open { place: ItemPlace { window: 1, cell: 0x0102 }, count: 850 }.to_wire_bytes(), [172, 1, 2, 1, 0x52, 3, 0, 0]);
}
