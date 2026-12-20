//! Unit tests of `src/game/src/stone_setting.rs`; compiled into that module as its `tests` child.

use hyunasf_protocol::generated::constants::{ITEM_USE, WEARABLE_HEAD};

use super::*;

const SWORD: u32 = 19;
const ARMOR: u32 = 11299;
const HELMET: u32 = 12209;
const POTION: u32 = 27001;
const WEAPON_STONE: u32 = 28030;
const BETTER_WEAPON_STONE: u32 = 28430;
const OTHER_WEAPON_STONE: u32 = 28031;
const ARMOR_STONE: u32 = 28040;

fn stone(vnum: u32, wear_flags: u32, kind_value: i32) -> ItemTable {
    let mut values = [0; 6];
    values[STONE_KIND_VALUE_INDEX] = kind_value;
    ItemTable { vnum, kind: ITEM_METIN as u8, wear_flags, values, ..ItemTable::default() }
}

fn tables() -> BootTables {
    let items = [
        ItemTable { vnum: SWORD, kind: ITEM_WEAPON as u8, wear_flags: WEARABLE_WEAPON, ..ItemTable::default() },
        ItemTable { vnum: ARMOR, kind: ITEM_ARMOR as u8, wear_flags: WEARABLE_BODY, ..ItemTable::default() },
        ItemTable { vnum: HELMET, kind: ITEM_ARMOR as u8, wear_flags: WEARABLE_HEAD, ..ItemTable::default() },
        ItemTable { vnum: POTION, kind: ITEM_USE as u8, ..ItemTable::default() },
        stone(WEAPON_STONE, WEARABLE_WEAPON, 17),
        stone(BETTER_WEAPON_STONE, WEARABLE_WEAPON, 17),
        stone(OTHER_WEAPON_STONE, WEARABLE_WEAPON, 18),
        stone(ARMOR_STONE, WEARABLE_BODY, 30),
        stone(BROKEN_STONE_VNUM, 0, 0),
    ];
    BootTables { items: items.into_iter().map(|item| (item.vnum, item)).collect(), ..BootTables::default() }
}

fn socket_of(stone_vnum: u32, target_vnum: u32, sockets: [i32; 6]) -> Result<usize, &'static str> {
    let tables = tables();
    let target = PlayerItem { vnum: target_vnum, sockets, ..PlayerItem::default() };
    socket_for_stone(tables.item(stone_vnum).unwrap(), &target, tables.item(target_vnum).unwrap(), &tables)
}

#[test]
fn a_stone_takes_the_first_free_socket_of_an_item_it_fits() {
    assert_eq!(socket_of(WEAPON_STONE, SWORD, [1, 1, 1, 0, 0, 0]), Ok(0));
    assert_eq!(socket_of(WEAPON_STONE, SWORD, [OTHER_WEAPON_STONE as i32, 1, 1, 0, 0, 0]), Ok(1));
    assert_eq!(socket_of(WEAPON_STONE, SWORD, [OTHER_WEAPON_STONE as i32, BROKEN_STONE_VNUM as i32, 2, 0, 0, 0]), Ok(2), "a broken piece keeps its socket busy");
    assert_eq!(socket_of(ARMOR_STONE, ARMOR, [1, 0, 0, 0, 0, 0]), Ok(0));
}

#[test]
fn what_cannot_be_set_says_why() {
    assert_eq!(socket_of(WEAPON_STONE, SWORD, [0; 6]), Err(NO_FREE_SOCKET_LINE));
    assert_eq!(socket_of(WEAPON_STONE, SWORD, [OTHER_WEAPON_STONE as i32, BROKEN_STONE_VNUM as i32, 0, 0, 0, 0]), Err(NO_FREE_SOCKET_LINE));
    // The sockets after the stones' three hold other things (times, counters), never a stone.
    assert_eq!(socket_of(WEAPON_STONE, SWORD, [0, 0, 0, 1, 1, 1]), Err(NO_FREE_SOCKET_LINE));
    // One stone of a kind, whatever its grade.
    assert_eq!(socket_of(BETTER_WEAPON_STONE, SWORD, [WEAPON_STONE as i32, 1, 1, 0, 0, 0]), Err(SAME_KIND_LINE));
    assert_eq!(socket_of(ARMOR_STONE, SWORD, [1, 1, 1, 0, 0, 0]), Err(NOT_FOR_WEAPONS_LINE));
    assert_eq!(socket_of(WEAPON_STONE, ARMOR, [1, 1, 1, 0, 0, 0]), Err(NOT_FOR_THIS_ITEM_LINE));
    assert_eq!(socket_of(ARMOR_STONE, HELMET, [1, 1, 1, 0, 0, 0]), Err(NOT_FOR_THIS_ITEM_LINE), "of the armors only the body armor takes stones");
    assert_eq!(socket_of(WEAPON_STONE, POTION, [1, 1, 1, 0, 0, 0]), Err(NO_FREE_SOCKET_LINE));
}

#[test]
fn about_three_in_ten_stones_hold() {
    let mut random = fastrand::Rng::with_seed(7);
    let held = (0..10_000).filter(|_| stone_holds(&mut random)).count();
    assert!((2_800..=3_200).contains(&held), "{held} of 10000");
}

#[test]
fn a_remover_takes_every_set_stone_and_leaves_a_broken_piece_in_its_socket() {
    use hyunasf_protocol::generated::constants::ITEM_FLAG_REFINEABLE;
    let refinable = ItemTable { flags: ITEM_FLAG_REFINEABLE, ..ItemTable::default() };
    let broken = BROKEN_STONE_VNUM as i32;
    let target = PlayerItem { sockets: [WEAPON_STONE as i32, broken, 1, 5, 0, 0], ..PlayerItem::default() };
    assert_eq!(take_stones_out(&target, &refinable), Ok(Some(TakenStones { stones: vec![WEAPON_STONE], sockets: [broken, broken, 1, 5, 0, 0] })), "the sockets after the stones' three are left alone");
    assert_eq!(take_stones_out(&PlayerItem { sockets: [broken, 1, 2, 0, 0, 0], ..PlayerItem::default() }, &refinable), Err(NO_STONES_LINE));
    assert_eq!(take_stones_out(&target, &ItemTable::default()), Ok(None), "only refinable items give stones");
}

#[test]
fn cleaning_moves_the_stones_to_the_front_and_frees_the_sockets_after_them() {
    let broken = BROKEN_STONE_VNUM as i32;
    assert_eq!(clean_broken_pieces(&[broken, WEAPON_STONE as i32, 1, 0, 0, 0]), Ok([WEAPON_STONE as i32, 1, 1, 0, 0, 0]));
    assert_eq!(clean_broken_pieces(&[broken, broken, 0, 0, 0, 0]), Ok([1, 1, 0, 0, 0, 0]));
    // A socket that had nothing stays without; the sockets past the stone sockets are not touched.
    assert_eq!(clean_broken_pieces(&[WEAPON_STONE as i32, broken, 0, 7, 0, 0]), Ok([WEAPON_STONE as i32, 1, 0, 7, 0, 0]));
}

#[test]
fn cleaning_an_item_without_broken_pieces_is_refused() {
    assert_eq!(clean_broken_pieces(&[WEAPON_STONE as i32, 1, 0, BROKEN_STONE_VNUM as i32, 0, 0]), Err(NO_BROKEN_PIECES_LINE));
}

#[test]
fn only_the_cleaning_scroll_cleans() {
    assert!(is_socket_cleaner(&ItemTable { kind: ITEM_USE as u8, sub_type: USE_CLEAN_SOCKET as u8, ..ItemTable::default() }));
    assert!(!is_socket_cleaner(&ItemTable { kind: ITEM_USE as u8, sub_type: USE_DETACHMENT as u8, ..ItemTable::default() }));
}
