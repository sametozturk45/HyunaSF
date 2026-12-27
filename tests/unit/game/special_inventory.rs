//! Unit tests of `src/game/src/special_inventory.rs`; compiled into that module as its `tests` child.

use super::*;
use hyunasf_protocol::generated::constants::{COSTUME_ACCE, COSTUME_BODY, COSTUME_HAIR, COSTUME_MOUNT, COSTUME_WEAPON};

fn item(vnum: u32, kind: u32, sub_type: u32) -> ItemTable {
    ItemTable { vnum, kind: kind as u8, sub_type: sub_type as u8, ..ItemTable::default() }
}

#[test]
fn every_special_cell_belongs_to_the_kind_whose_pages_hold_it() {
    assert_eq!(SpecialInventoryKind::of_cell(0), None);
    assert_eq!(SpecialInventoryKind::of_cell(179), None, "the last cell of the normal pages");
    assert_eq!(SpecialInventoryKind::of_cell(180), Some(SpecialInventoryKind::Books));
    assert_eq!(SpecialInventoryKind::of_cell(359), Some(SpecialInventoryKind::Books));
    assert_eq!(SpecialInventoryKind::of_cell(360), Some(SpecialInventoryKind::Stones));
    assert_eq!(SpecialInventoryKind::of_cell(540), Some(SpecialInventoryKind::UpgradeItems));
    assert_eq!(SpecialInventoryKind::of_cell(720), Some(SpecialInventoryKind::Chests));
    assert_eq!(SpecialInventoryKind::of_cell(900), Some(SpecialInventoryKind::BonusChangers));
    assert_eq!(SpecialInventoryKind::of_cell(1079), Some(SpecialInventoryKind::BonusChangers));
    assert_eq!(SpecialInventoryKind::of_cell(1080), None, "the first worn cell");
    assert_eq!(SpecialInventoryKind::of_cell(1169), None, "nothing lies between the belt and the costumes");
    assert_eq!(SpecialInventoryKind::of_cell(1170), Some(SpecialInventoryKind::Costumes));
    assert_eq!(SpecialInventoryKind::of_cell(1349), Some(SpecialInventoryKind::Costumes));
    assert_eq!(SpecialInventoryKind::of_cell(1350), None);
}

#[test]
fn each_kind_takes_its_own_items_and_no_others() {
    let skill_book = item(50300, ITEM_SKILLBOOK, 0);
    let soul_stone = item(50513, ITEM_USE, 0);
    let spirit_stone = item(28030, ITEM_METIN, METIN_NORMAL);
    let leather = item(30003, ITEM_MATERIAL, MATERIAL_LEATHER);
    let chest = item(50006, ITEM_GIFTBOX, 0);
    let bonus_changer = item(71084, ITEM_USE, USE_CHANGE_ATTRIBUTE);
    let bonus_adder = item(71085, ITEM_USE, USE_ADD_ATTRIBUTE);
    let sword = item(19, 1, 0);
    let takers = |proto: &ItemTable| SpecialInventoryKind::ALL.into_iter().filter(|kind| kind.takes(proto)).collect::<Vec<_>>();

    assert_eq!(takers(&skill_book), [SpecialInventoryKind::Books]);
    assert_eq!(takers(&soul_stone), [SpecialInventoryKind::Books], "a book by its number alone");
    assert_eq!(takers(&spirit_stone), [SpecialInventoryKind::Stones]);
    assert_eq!(takers(&leather), [SpecialInventoryKind::UpgradeItems]);
    assert_eq!(takers(&item(27992, ITEM_USE, 0)), [SpecialInventoryKind::UpgradeItems], "an upgrade item by its number alone");
    assert_eq!(takers(&chest), [SpecialInventoryKind::Chests]);
    assert_eq!(takers(&item(27987, ITEM_USE, 0)), [SpecialInventoryKind::Chests], "a chest by its number alone");
    assert_eq!(takers(&bonus_changer), [SpecialInventoryKind::BonusChangers]);
    assert_eq!(takers(&bonus_adder), [SpecialInventoryKind::BonusChangers]);
    for sub_type in [COSTUME_BODY, COSTUME_HAIR, COSTUME_MOUNT, COSTUME_ACCE, COSTUME_WEAPON] {
        assert_eq!(takers(&item(57571, ITEM_COSTUME, sub_type)), [SpecialInventoryKind::Costumes]);
    }
    assert!(takers(&sword).is_empty());
}

#[test]
fn a_normal_cell_takes_everything_and_a_special_one_only_what_the_item_table_knows_as_its_kind() {
    let skill_book = item(50300, ITEM_SKILLBOOK, 0);
    assert!(cell_takes(0, None));
    assert!(cell_takes(0, Some(&skill_book)));
    assert!(cell_takes(180, Some(&skill_book)));
    assert!(!cell_takes(360, Some(&skill_book)), "a book on the stones' pages");
    assert!(!cell_takes(180, None), "an item the item table does not know");
}
