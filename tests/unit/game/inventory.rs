//! Unit tests of `src/game/src/inventory.rs`; compiled into that module as its `tests` child.

use super::*;
use bytes::{BufMut, BytesMut};
use hyunasf_protocol::generated::tables::ItemTable;

fn item(id: u32, window: u8, pos: u16, vnum: u32) -> PlayerItem {
    PlayerItem { id, window, pos, vnum, count: 1, ..PlayerItem::default() }
}

fn tables_knowing(vnums: &[u32]) -> BootTables {
    let items = vnums.iter().map(|vnum| (*vnum, ItemTable { vnum: *vnum, flags: 0x10 | vnum, anti_flags: 0x2, ..ItemTable::default() })).collect();
    BootTables { items, ..BootTables::default() }
}

#[test]
fn the_payload_is_a_count_followed_by_items() {
    let mut payload = BytesMut::new();
    payload.put_u32_le(2);
    item(1, WINDOW_INVENTORY, 0, 11).encode(&mut payload);
    item(2, WINDOW_EQUIPMENT, 3, 12).encode(&mut payload);
    let items = Inventory::decode_payload(&payload).unwrap();
    assert_eq!(items.iter().map(|item| item.id).collect::<Vec<_>>(), [1, 2]);

    // A count larger than the payload holds is refused without reading on.
    let mut lying = BytesMut::new();
    lying.put_u32_le(1_000_000);
    assert!(Inventory::decode_payload(&lying).is_err());
    assert!(Inventory::decode_payload(&[1, 0]).is_err());
}

#[test]
fn items_are_described_with_the_flags_of_their_item_table_entry() {
    let tables = tables_knowing(&[11, 12]);
    let mut inventory = Inventory::default();
    inventory.load(vec![item(1, WINDOW_INVENTORY, 4, 11), item(2, WINDOW_EQUIPMENT, 3, 12)], Some(&tables));
    let packets = inventory.item_set_packets(Some(&tables));
    assert_eq!(packets.len(), 2);
    let carried = packets.iter().find(|packet| packet.cell.window_type == WINDOW_INVENTORY).unwrap();
    assert_eq!((carried.cell.cell, carried.vnum, carried.count, carried.flags, carried.anti_flags), (4, 11, 1, 0x10 | 11, 0x2));
}

#[test]
fn unknown_items_are_left_out_and_clashing_cells_move_to_a_free_one() {
    let tables = tables_knowing(&[11]);
    let mut inventory = Inventory::default();
    inventory.load(vec![item(1, WINDOW_INVENTORY, 0, 11), item(2, WINDOW_INVENTORY, 0, 11), item(3, WINDOW_INVENTORY, 1, 999)], Some(&tables));
    assert_eq!(inventory.len(), 2, "the unknown item is gone");
    let cells: Vec<u16> = inventory.item_set_packets(Some(&tables)).iter().map(|packet| packet.cell.cell).collect();
    assert_eq!(cells, [0, 1], "the second item took the first free cell");
}

fn tables_with_sizes(sizes: &[(u32, u8)]) -> BootTables {
    let items = sizes.iter().map(|(vnum, size)| (*vnum, ItemTable { vnum: *vnum, size: *size, ..ItemTable::default() })).collect();
    BootTables { items, ..BootTables::default() }
}

#[test]
fn a_tall_item_also_covers_the_cells_under_its_own() {
    let tables = tables_with_sizes(&[(11, 3), (12, 1)]);
    let mut inventory = Inventory::default();
    inventory.load(vec![item(1, WINDOW_INVENTORY, 2, 11)], Some(&tables));
    // Cells 2, 7 and 12 are taken (5 columns per row); 17 is free.
    for covered in [2, 7, 12] {
        assert!(!inventory.fits(covered, 1, &[], Some(&tables)), "cell {covered}");
    }
    assert!(inventory.fits(17, 1, &[], Some(&tables)));
    assert!(inventory.fits(3, 1, &[], Some(&tables)), "the neighbour column is free");
    // The item itself may be asked about its own cells (moving it one row down overlaps itself).
    assert!(inventory.fits(7, 3, &[1], Some(&tables)));
}

#[test]
fn an_item_that_would_reach_into_the_next_page_does_not_fit() {
    let tables = tables_with_sizes(&[(11, 2)]);
    let inventory = Inventory::default();
    // The last row of page 0 is cells 40..45; a two row item cannot start there.
    assert!(!inventory.fits(40, 2, &[], Some(&tables)));
    assert!(inventory.fits(35, 2, &[], Some(&tables)));
    assert!(!inventory.fits(INVENTORY_CELL_COUNT - 5, 2, &[], Some(&tables)), "nor past the end of the inventory");
}

#[test]
fn items_that_load_on_top_of_a_tall_item_move_to_a_free_place() {
    let tables = tables_with_sizes(&[(11, 2), (12, 1)]);
    let mut inventory = Inventory::default();
    // The armor covers cells 0 and 5; the dagger was stored on cell 5 and has to move.
    inventory.load(vec![item(1, WINDOW_INVENTORY, 0, 11), item(2, WINDOW_INVENTORY, 5, 12)], Some(&tables));
    let dagger = inventory.item_set_packets(Some(&tables)).into_iter().find(|packet| packet.vnum == 12).unwrap();
    assert_eq!(dagger.cell.cell, 1, "the first free cell");
}

#[test]
fn the_first_free_cell_looks_for_room_for_the_whole_item() {
    let tables = tables_with_sizes(&[(11, 1), (12, 2)]);
    let mut inventory = Inventory::default();
    // Cells 0 to 4 of the first row are taken, so a two row item starts at the second row... which is free.
    inventory.load((0..5).map(|cell| item(u32::from(cell) + 1, WINDOW_INVENTORY, cell, 11)).collect(), Some(&tables));
    assert_eq!(inventory.first_free_cell(1, &[], Some(&tables)), Some(5));
    assert_eq!(inventory.first_free_cell(2, &[], Some(&tables)), Some(5));
}

/// `docs/plans/apply-random.md` AR4: the item packet carries the rolled random base bonuses (type, value, path per
/// apply slot) as they are in the item, the minus value of the serpent armour and the new apply types included; an
/// emptied cell carries none.
#[test]
fn the_item_packet_carries_the_rolled_random_bonuses_of_the_item() {
    use hyunasf_protocol::apply_types::APPLY_SUNGMA_IMMUNE;
    use hyunasf_protocol::generated::tables::PlayerItemApplyRandom;
    let mut rolled = item(3, WINDOW_INVENTORY, 2, 11);
    rolled.apply_random[0] = PlayerItemApplyRandom { kind: hyunasf_protocol::generated::constants::APPLY_MOV_SPEED as u8, value: -15, path: 1 };
    rolled.apply_random[2] = PlayerItemApplyRandom { kind: APPLY_SUNGMA_IMMUNE as u8, value: 7, path: 11 };
    let packet = item_set_packet(&rolled, None);
    assert_eq!(packet.apply_random, rolled.apply_random);
    assert_eq!(new_item_set_packet(&rolled, None).apply_random, rolled.apply_random);
    let decoded = ItemSet::decode(&mut &packet.to_wire_bytes()[..]).unwrap();
    assert_eq!(decoded.apply_random, rolled.apply_random, "through the wire too");
    assert_eq!(item_set_packet(&item(4, WINDOW_INVENTORY, 3, 11), None).apply_random, PlayerItem::default().apply_random);
    assert_eq!(item_delete_packet((WINDOW_INVENTORY, 2)).apply_random, ItemDelDeprecated::default().apply_random);
}

#[test]
fn worn_items_sit_behind_the_carried_cells_for_the_client() {
    let worn = item(2, WINDOW_EQUIPMENT, 4, 12);
    assert_eq!(item_set_packet(&worn, None).cell, ItemPos { window_type: WINDOW_INVENTORY, cell: INVENTORY_CELL_COUNT + 4 });
    assert_eq!(slot_of_client_cell(&ItemPos { window_type: WINDOW_INVENTORY, cell: INVENTORY_CELL_COUNT + 4 }), Some((WINDOW_EQUIPMENT, 4)));
    assert_eq!(slot_of_client_cell(&ItemPos { window_type: WINDOW_INVENTORY, cell: 9 }), Some((WINDOW_INVENTORY, 9)));
    assert_eq!(slot_of_client_cell(&ItemPos { window_type: WINDOW_INVENTORY, cell: 1170 }), Some((WINDOW_INVENTORY, 1170)), "a costume page is carried, not worn");
    assert_eq!(slot_of_client_cell(&ItemPos { window_type: WINDOW_INVENTORY, cell: 1160 }), None, "a cell no page has");
    assert_eq!(slot_of_client_cell(&ItemPos { window_type: 3, cell: 9 }), None);
    assert_eq!(item_delete_packet((WINDOW_INVENTORY, 9)).cell.cell, 9);
}

#[test]
fn other_windows_are_not_shown_at_login() {
    let mut inventory = Inventory::default();
    inventory.load(vec![item(1, 3, 0, 11)], None);
    assert_eq!(inventory.len(), 1);
    assert!(inventory.item_set_packets(None).is_empty());
}

#[test]
fn a_new_item_opens_the_free_sockets_its_table_gives() {
    let mut tables = tables_knowing(&[19, 27001]);
    tables.items.get_mut(&19).unwrap().gain_socket_pct = 3;
    assert_eq!(new_item(19, 1, Some(&tables)).sockets, [1, 1, 1, 0, 0, 0]);
    assert_eq!(new_item(27001, 5, Some(&tables)).sockets, [0; 6], "a potion has none");
    tables.items.get_mut(&19).unwrap().gain_socket_pct = 9;
    assert_eq!(new_item(19, 1, Some(&tables)).sockets, [1; 6], "never more than six");
    assert_eq!(new_item(19, 1, None).sockets, [0; 6]);
}

#[test]
fn nothing_joins_a_stack_that_lies_on_the_table_of_a_trade() {
    let mut inventory = Inventory::default();
    inventory.load(vec![item(1, WINDOW_INVENTORY, 4, 11), item(2, WINDOW_INVENTORY, 5, 11)], Some(&tables_knowing(&[11])));
    assert_eq!(inventory.stack_with_room(11, 1, 200), Some((WINDOW_INVENTORY, 4)));
    inventory.set_offered([1].into());
    assert_eq!(inventory.stack_with_room(11, 1, 200), Some((WINDOW_INVENTORY, 5)));
    inventory.set_offered(BTreeSet::new());
    assert_eq!(inventory.stack_with_room(11, 1, 200), Some((WINDOW_INVENTORY, 4)));
}
