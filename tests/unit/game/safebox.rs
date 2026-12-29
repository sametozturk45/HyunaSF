//! Unit tests of `src/game/src/safebox.rs`; compiled into that module as its `tests` child.

use std::time::Duration;

use hyunasf_protocol::generated::constants::{ITEM_DS, LIMIT_REAL_TIME};
use hyunasf_protocol::generated::tables::ItemTable;

use super::*;
use crate::inventory::WINDOW_EQUIPMENT;

const ACCOUNT_ID: u32 = 5;
const SWORD: u32 = 10;
const POTION: u32 = 27_001;
const BOUND_POTION: u32 = 27_002;
const RING: u32 = 70_001;
const STONE: u32 = 111_000;

fn tables() -> BootTables {
    let mut items = [
        ItemTable { vnum: SWORD, size: 2, ..ItemTable::default() },
        ItemTable { vnum: POTION, size: 1, flags: ITEM_FLAG_STACKABLE, ..ItemTable::default() },
        ItemTable { vnum: BOUND_POTION, size: 1, flags: ITEM_FLAG_STACKABLE, anti_flags: ITEM_ANTIFLAG_STACK | ITEM_ANTIFLAG_SAFEBOX, ..ItemTable::default() },
        ItemTable { vnum: RING, size: 1, flags: ITEM_FLAG_IRREMOVABLE, ..ItemTable::default() },
        ItemTable { vnum: SAFEBOX_EXPANSION_VNUM, size: 1, ..ItemTable::default() },
        ItemTable { vnum: STONE, size: 1, kind: ITEM_DS as u8, ..ItemTable::default() },
    ];
    (items[5].limits[0].kind, items[5].limits[0].value) = (LIMIT_REAL_TIME as u8, 3_600);
    BootTables { items: items.into_iter().map(|item| (item.vnum, item)).collect(), ..BootTables::default() }
}

fn item(id: u32, vnum: u32, pos: u16, count: u32) -> PlayerItem {
    PlayerItem { id, vnum, pos, count, window: 3, owner: ACCOUNT_ID, ..PlayerItem::default() }
}

fn safebox(items: Vec<PlayerItem>) -> Storage {
    Storage::new(StorageKind::Safebox, ACCOUNT_ID, false, items, Some(&tables()))
}

/// The items as (id, cell, count).
fn contents(storage: &Storage) -> Vec<(u32, u16, u32)> {
    storage.items.values().map(|item| (item.id, item.pos, item.count)).collect()
}

fn headers(change: &ItemChange) -> Vec<u8> {
    change.packets.iter().map(|packet| packet[0]).collect()
}

#[test]
fn a_storage_stays_shut_for_ten_seconds_after_it_was_asked_for_or_closed() {
    let (mut door, start) = (StorageDoor::default(), Instant::now());
    let after = |seconds: u64| start + Duration::from_secs(seconds);
    assert!(door.enter(StorageKind::Safebox, "secret", false, start).is_ok());
    assert!(door.accept(StorageKind::Safebox));
    assert_eq!(door.enter(StorageKind::Safebox, "secret", true, after(20)), Err(OpeningRefusal::Line(ALREADY_OPEN_LINE)));
    door.closed(StorageKind::Safebox, after(20));
    assert_eq!(door.enter(StorageKind::Safebox, "secret", false, after(29)), Err(OpeningRefusal::Line(TOO_SOON_LINE)));
    assert!(door.enter(StorageKind::Mall, "secret", false, after(29)).is_ok(), "the mall has a clock of its own");
    assert!(door.accept(StorageKind::Mall));
    assert!(door.enter(StorageKind::Safebox, "secret", false, after(30)).is_ok());
}

#[test]
fn a_password_has_one_to_six_letters() {
    let mut door = StorageDoor::default();
    for wrong in ["", "1234567"] {
        assert_eq!(door.enter(StorageKind::Mall, wrong, false, Instant::now()), Err(OpeningRefusal::Line(WRONG_PASSWORD_LINE)));
    }
    assert!(door.enter(StorageKind::Mall, "123456", false, Instant::now()).is_ok());
}

#[test]
fn an_account_with_a_password_is_found_out_once_and_may_enter_it_at_once() {
    let (mut door, now) = (StorageDoor::default(), Instant::now());
    assert_eq!(door.knock(StorageKind::Safebox, false, now), Ok(Knock::Ask(FixedCString::from_text("000000"))));
    assert_eq!(door.reject(), Some(StorageKind::Safebox));
    assert_eq!(door.knock(StorageKind::Mall, false, now), Ok(Knock::PasswordNeeded), "nothing is tried again");
    assert!(door.enter(StorageKind::Safebox, "wrong", false, now).is_ok());
    assert_eq!(door.reject(), None, "a typed password that is wrong is simply wrong");
    assert_eq!(door.enter(StorageKind::Safebox, "wrong", false, now), Err(OpeningRefusal::Line(TOO_SOON_LINE)), "guessing takes its time");
}

#[test]
fn only_one_storage_is_asked_for_at_a_time_and_only_its_answer_counts() {
    let (mut door, now) = (StorageDoor::default(), Instant::now());
    door.enter(StorageKind::Safebox, "secret", false, now).unwrap();
    assert_eq!(door.enter(StorageKind::Mall, "secret", false, now), Err(OpeningRefusal::Silent));
    assert!(!door.accept(StorageKind::Mall));
    assert!(door.accept(StorageKind::Safebox));
    assert!(!door.accept(StorageKind::Safebox), "answered already");
    // An answer that never came does not keep the storages shut for ever.
    door.enter(StorageKind::Mall, "secret", false, now).unwrap();
    assert!(door.enter(StorageKind::Safebox, "secret", false, now + ANSWER_PATIENCE).is_ok());
    door.forget_attempt();
    assert!(!door.accept(StorageKind::Safebox));
}

#[test]
fn the_safebox_has_one_page_or_three_and_the_mall_always_three() {
    let size_packet = |kind, is_large| Storage::new(kind, ACCOUNT_ID, is_large, Vec::new(), Some(&tables())).opening_packets(None);
    assert_eq!(size_packet(StorageKind::Safebox, false), [vec![game_to_client::SAFEBOX_SIZE, 9]]);
    assert_eq!(size_packet(StorageKind::Safebox, true), [vec![game_to_client::SAFEBOX_SIZE, 27]]);
    assert_eq!(size_packet(StorageKind::Mall, false), [vec![game_to_client::MALL_OPEN, 27]]);
}

#[test]
fn items_without_a_place_are_not_shown() {
    // The second sword starts under the first one; cell 45 is on the second page; the last item is unknown.
    let storage = safebox(vec![item(1, SWORD, 0, 1), item(2, SWORD, 5, 1), item(3, POTION, 45, 1), item(4, 999, 7, 1), item(5, POTION, 44, 2), item(6, SWORD, 43, 1)]);
    assert_eq!(contents(&storage), [(1, 0, 1), (5, 44, 2)], "a tall item does not hang out at the bottom");
    let packets = storage.opening_packets(Some(&tables()));
    let shown = ItemSet::decode(&mut &packets[1][..]).unwrap();
    assert_eq!((shown.header, shown.cell.window_type, shown.cell.cell, shown.vnum), (game_to_client::SAFEBOX_SET, 3, 0, SWORD));
}

#[test]
fn what_may_be_stored_and_where() {
    let (tables, storage) = (tables(), safebox(vec![item(1, SWORD, 0, 1)]));
    let check = |vnum, position, is_carried| storage.check_deposit(&item(9, vnum, 0, 1), position, is_carried, &tables);
    assert_eq!(check(POTION, 1, true), Ok(()));
    assert_eq!(check(POTION, 5, true), Err(Some(NO_PLACE_LINE)), "the sword covers it");
    assert_eq!(check(POTION, 45, true), Err(Some(NO_PLACE_LINE)), "outside");
    assert_eq!(check(BOUND_POTION, 1, true), Err(Some(NOT_TO_STORE_LINE)));
    assert_eq!(check(SAFEBOX_EXPANSION_VNUM, 1, true), Err(Some(NOT_TO_STORE_LINE)));
    assert_eq!((check(RING, 1, true), check(RING, 1, false)), (Ok(()), Err(Some(NOT_TO_STORE_LINE))), "it cannot be taken off");
    assert_eq!(check(999, 1, true), Err(None));
}

#[test]
fn a_stored_item_belongs_to_the_account() {
    let mut storage = safebox(Vec::new());
    let change = storage.put(PlayerItem { id: 9, vnum: POTION, window: 1, pos: 30, count: 4, owner: 900, ..PlayerItem::default() }, 12, Some(&tables()));
    assert_eq!(change.saves, [item(9, POTION, 12, 4)]);
    assert_eq!(headers(&change), [game_to_client::SAFEBOX_SET]);
    let (taken, packet) = storage.take(12).unwrap();
    assert_eq!((taken.id, packet), (9, vec![game_to_client::SAFEBOX_DEL, 12]));
    assert!(storage.take(12).is_none());
}

#[test]
fn a_stack_goes_onto_another_as_far_as_there_is_room() {
    let (tables, mut storage) = (tables(), safebox(vec![item(1, POTION, 0, 50), item(2, POTION, 1, STACK_LIMIT - 20), item(3, POTION, 2, 5)]));
    let change = storage.move_item(0, 1, 0, &tables);
    assert_eq!(contents(&storage), [(1, 0, 30), (2, 1, STACK_LIMIT), (3, 2, 5)], "the rest stays where it was");
    assert_eq!((change.saves.len(), change.destroys.len()), (2, 0));
    assert!(storage.move_item(0, 1, 0, &tables).packets.is_empty(), "full");

    let change = storage.move_item(2, 0, 5, &tables);
    assert_eq!(contents(&storage), [(1, 0, 35), (2, 1, STACK_LIMIT)]);
    assert_eq!((change.destroys.as_slice(), headers(&change)), (&[3][..], vec![game_to_client::SAFEBOX_DEL, game_to_client::SAFEBOX_SET]));
}

#[test]
fn stacks_with_different_sockets_stay_apart() {
    let mut storage = safebox(vec![item(1, POTION, 0, 5), PlayerItem { sockets: [1, 0, 0, 0, 0, 0], ..item(2, POTION, 1, 5) }]);
    assert!(storage.move_item(0, 1, 0, &tables()).packets.is_empty());
    assert_eq!(contents(&storage), [(1, 0, 5), (2, 1, 5)]);
}

#[test]
fn nobody_moves_more_than_there_is_or_less_than_nothing() {
    let (tables, mut storage) = (tables(), safebox(vec![item(1, POTION, 0, 5), item(2, POTION, 1, 5)]));
    for (from, to, count) in [(0, 1, 6), (0, 1, -3), (0, 0, 1), (3, 1, 1), (0, 45, 0)] {
        let change = storage.move_item(from, to, count, &tables);
        assert!(change.packets.is_empty() && change.saves.is_empty(), "{from} -> {to}, {count}");
    }
    assert_eq!(contents(&storage), [(1, 0, 5), (2, 1, 5)]);
}

#[test]
fn an_item_moves_as_a_whole_to_a_free_place() {
    let (tables, mut storage) = (tables(), safebox(vec![item(1, SWORD, 0, 1), item(2, POTION, 11, 8)]));
    assert!(storage.move_item(0, 6, 0, &tables).packets.is_empty(), "the potion lies under it");
    let change = storage.move_item(0, 5, 0, &tables);
    assert_eq!((headers(&change), change.saves), (vec![game_to_client::SAFEBOX_DEL, game_to_client::SAFEBOX_SET], vec![item(1, SWORD, 5, 1)]));
    storage.move_item(11, 20, 3, &tables);
    assert_eq!(contents(&storage), [(1, 5, 1), (2, 20, 8)], "a part of a stack takes the rest along");
}

#[test]
fn a_withdrawn_item_goes_only_where_the_inventory_has_room_for_it() {
    let tables = tables();
    let mut inventory = Inventory::default();
    inventory.load(vec![PlayerItem { id: 7, window: WINDOW_INVENTORY, pos: 6, vnum: POTION, count: 1, ..PlayerItem::default() }], Some(&tables));
    let ask = |vnum, window_type, cell| place_for_withdrawal(&inventory, &item(1, vnum, 0, 1), &ItemPos { window_type, cell }, &tables);
    assert_eq!(ask(SWORD, WINDOW_INVENTORY, 0), Ok((WINDOW_INVENTORY, 0)));
    assert_eq!(ask(SWORD, WINDOW_INVENTORY, 1), Err(None), "the potion lies on its lower cell");
    assert_eq!(ask(SWORD, WINDOW_DRAGON_SOUL, 0), Err(Some(NO_PLACE_LINE)));
    assert_eq!(ask(SWORD, WINDOW_EQUIPMENT, 4), Err(None));
    let worn_cell = inventory::client_cell((WINDOW_EQUIPMENT, 4));
    assert_eq!(ask(SWORD, worn_cell.window_type, worn_cell.cell), Err(None), "nothing is worn right out of a storage");
    let special_cell = crate::special_inventory::SpecialInventoryKind::Books.first_cell();
    assert_eq!(ask(POTION, WINDOW_INVENTORY, special_cell), Err(None), "it is no book");
}

#[test]
fn a_stone_goes_into_the_stone_inventory_and_finds_its_box() {
    let (tables, inventory) = (tables(), Inventory::default());
    let ask = |window_type, cell| place_for_withdrawal(&inventory, &item(1, STONE, 0, 1), &ItemPos { window_type, cell }, &tables);
    let own_box = dragon_soul::box_cells(tables.item(STONE).unwrap(), STONE).unwrap();
    assert_eq!(ask(WINDOW_INVENTORY, 0), Err(Some(NO_PLACE_LINE)));
    assert_eq!(ask(WINDOW_DRAGON_SOUL, own_box.start + 3), Ok((WINDOW_DRAGON_SOUL, own_box.start + 3)));
    assert_eq!(ask(WINDOW_DRAGON_SOUL, own_box.end), Ok((WINDOW_DRAGON_SOUL, own_box.start)));
}

#[test]
fn only_a_stone_of_the_mall_starts_its_time_when_it_is_taken_out() {
    let seconds = |kind, vnum| {
        let mut taken = item(1, vnum, 0, 1);
        unwrap_item(kind, &mut taken, &tables(), &mut fastrand::Rng::with_seed(1));
        taken.sockets[dragon_soul::SOCKET_REMAINING_SECONDS]
    };
    assert_eq!((seconds(StorageKind::Mall, STONE), seconds(StorageKind::Safebox, STONE), seconds(StorageKind::Mall, POTION)), (3_600, 0, 0));
}
