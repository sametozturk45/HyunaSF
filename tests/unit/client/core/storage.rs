//! Unit tests of `src/client/core/src/storage.rs`; compiled into that module as its `tests` child.

use hyunasf_protocol::generated::client_to_game::SafeboxSize;

use super::*;

fn notice(packet_header: u8, bytes: &[u8]) -> Option<StorageNotice> {
    StorageNotice::decode(packet_header, bytes).unwrap()
}

#[test]
fn each_storage_opens_fills_and_empties_with_packets_of_its_own() {
    for (kind, opened, set, removed) in [(StorageKind::Safebox, 88, 85, 86), (StorageKind::Mall, 122, 128, 129)] {
        assert_eq!(notice(opened, &SafeboxSize { header: opened, size: 27 }.to_wire_bytes()), Some(StorageNotice::Opened { kind, rows: 27 }));
        let item = ItemSet { header: set, cell: ItemPos { window_type: kind.window(), cell: 130 }, vnum: 27001, count: 5, ..ItemSet::default() };
        assert_eq!(notice(set, &item.to_wire_bytes()), Some(StorageNotice::ItemPlaced { kind, cell: 130, vnum: 27001, properties: ItemProperties { count: 5, ..ItemProperties::default() } }));
        assert_eq!(notice(removed, &[removed, 130]), Some(StorageNotice::ItemRemoved { kind, cell: 130 }));
    }
    assert_eq!(notice(87, &[87]), Some(StorageNotice::WrongPassword));
    assert_eq!(notice(21, &ItemSet::default().to_wire_bytes()), None, "an item of the character is none of a storage");
}

#[test]
fn a_cut_packet_is_an_error_and_a_cell_no_storage_has_is_left_out() {
    let far = ItemSet { header: 85, cell: ItemPos { window_type: 3, cell: 256 }, ..ItemSet::default() }.to_wire_bytes();
    assert_eq!(notice(85, &far), None);
    assert!(StorageNotice::decode(85, &far[..59]).is_err(), "the size the old client's table names is too short");
    assert!(StorageNotice::decode(88, &[88]).is_err());
}

#[test]
fn requests_name_the_storages_cell_and_the_characters_place() {
    let place = ItemPlace { window: 1, cell: 0x0102 };
    assert_eq!(StorageRequest::PutIn { place, cell: 7 }.to_wire_bytes(), [70, 7, 1, 2, 1]);
    assert_eq!(StorageRequest::TakeOut { kind: StorageKind::Safebox, cell: 7, place }.to_wire_bytes(), [71, 7, 1, 2, 1]);
    assert_eq!(StorageRequest::TakeOut { kind: StorageKind::Mall, cell: 7, place }.to_wire_bytes(), [69, 7, 1, 2, 1]);
    assert_eq!(StorageRequest::MoveWithin { from: 7, to: 50 }.to_wire_bytes(), [77, 3, 7, 0, 3, 50, 0, 0, 0], "the whole stack, within the safebox");
}
