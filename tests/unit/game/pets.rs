//! Unit tests of `src/game/src/pets.rs`; compiled into that module as its `tests` child.

use hyunasf_protocol::generated::constants::{APPLY_MOV_SPEED, ITEM_COSTUME, PET_UPBRINGING};
use hyunasf_protocol::generated::tables::{ItemApply, PlayerTable};

use super::*;

const PET_SEAL: u32 = 57_581;
const PET_CELL: Slot = (WINDOW_INVENTORY, 3);

fn seal(pet: i32) -> ItemTable {
    let mut table = ItemTable { vnum: PET_SEAL, kind: ITEM_PET as u8, sub_type: PET_PAY as u8, size: 1, ..ItemTable::default() };
    table.values[0] = pet;
    table.applies[0] = ItemApply { kind: APPLY_MOV_SPEED as u8, value: 20 };
    table
}

fn tables_with(pet: i32) -> BootTables {
    BootTables { items: [(PET_SEAL, seal(pet))].into(), ..BootTables::default() }
}

/// A character with a pet item in cell 3 of the inventory.
fn owner(tables: &BootTables, active: i32) -> PlayerCharacter {
    let mut character = PlayerCharacter::new(7, PlayerTable { level: 1, hp: 100, ..PlayerTable::default() }, 1);
    let mut item = PlayerItem { id: 1, window: PET_CELL.0, pos: PET_CELL.1, vnum: PET_SEAL, count: 1, ..PlayerItem::default() };
    item.sockets[ACTIVE_SOCKET] = active;
    character.inventory.load(vec![item], Some(tables));
    character
}

fn moving_speed(character: &PlayerCharacter) -> u8 {
    character.update_packet().moving_speed
}

#[test]
fn only_items_that_call_a_pet_are_pet_items() {
    assert!(is_pet_item(&seal(34_437)));
    assert!(!is_pet_item(&ItemTable { sub_type: PET_UPBRINGING as u8, ..seal(34_437) }));
    assert!(!is_pet_item(&ItemTable { kind: ITEM_COSTUME as u8, ..seal(34_437) }));
    assert_eq!(pet_vnum(&seal(34_437)), Some(34_437));
    assert_eq!(pet_vnum(&seal(0)), None);
}

#[test]
fn the_item_of_a_pet_counts_and_says_so_only_while_the_pet_is_out() {
    let tables = tables_with(34_437);
    let mut character = owner(&tables, 0);
    let before = moving_speed(&character);
    assert_eq!(character.marked_pet_item(Some(&tables)), None);

    let called = character.pet_summoned(PET_CELL, Some(&tables));
    assert_eq!(called.saves[0].sockets[ACTIVE_SOCKET], 1);
    assert_eq!(moving_speed(&character), before + 20);
    assert_eq!(character.marked_pet_item(Some(&tables)), Some(PET_CELL));

    let sent_away = character.pet_dismissed(Some(&tables));
    assert_eq!(sent_away.saves[0].sockets[ACTIVE_SOCKET], 0);
    assert_eq!(moving_speed(&character), before);
}

#[test]
fn a_pet_that_comes_back_at_the_login_brings_its_bonuses_without_another_save() {
    let tables = tables_with(34_437);
    let mut character = owner(&tables, 1);
    let before = moving_speed(&character);
    let slot = character.marked_pet_item(Some(&tables)).expect("the item says its pet was out");
    assert!(character.pet_resumed(slot, Some(&tables)).saves.is_empty());
    assert_eq!(moving_speed(&character), before + 20);
}

#[test]
fn the_dungeon_pets_give_nothing_outside() {
    let tables = tables_with(DUNGEON_ONLY_PETS[0]);
    let mut character = owner(&tables, 0);
    let before = moving_speed(&character);
    character.pet_summoned(PET_CELL, Some(&tables));
    assert_eq!(moving_speed(&character), before);
}

#[test]
fn an_item_that_left_the_inventory_takes_its_pet_along() {
    let tables = tables_with(34_437);
    let mut character = owner(&tables, 0);
    character.pet_summoned(PET_CELL, Some(&tables));
    assert!(!character.has_lost_pet_item());
    character.inventory.take(PET_CELL);
    assert!(character.has_lost_pet_item());
    assert!(character.pet_dismissed(Some(&tables)).saves.is_empty(), "there is no item left to save");
    assert!(!character.has_lost_pet_item());
}
