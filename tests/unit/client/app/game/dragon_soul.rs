//! Unit tests of `src/client/app/src/game/dragon_soul.rs`; compiled into that module as its `tests` child.

use hyunasf_assets::formats::client_proto::{ClientItemDetails, ItemTypedValue};
use hyunasf_protocol::generated::constants::{ITEM_ARMOR, LIMIT_LEVEL};

use super::*;

fn item(item_type: u32, sub_type: u32, limit_kind: u32) -> ItemEntry {
    let mut details = ClientItemDetails { item_type: item_type as u8, sub_type: sub_type as u8, ..ClientItemDetails::default() };
    details.limits[0] = ItemTypedValue { kind: limit_kind as u8, value: 86_400 };
    ItemEntry { vnum: 1, details, ..ItemEntry::default() }
}

fn with_seconds_left(seconds: i32) -> ItemProperties {
    ItemProperties { count: 1, sockets: [seconds, 0, 0, 0, 0, 0], ..ItemProperties::default() }
}

#[test]
fn a_stones_vnum_says_its_kind_grade_step_and_strength() {
    assert_eq!(DragonStone::from_vnum(110_000), Some(DragonStone { kind: 0, grade: 0, step: 0, strength: 0 }));
    assert_eq!(DragonStone::from_vnum(143_210), Some(DragonStone { kind: 3, grade: 3, step: 2, strength: 1 }));
    assert_eq!(DragonStone::from_vnum(165_460), Some(DragonStone { kind: 5, grade: 5, step: 4, strength: 6 }));
    for no_stone in [0, 100_300, 109_999, 116_000, 110_500, 170_000] {
        assert_eq!(DragonStone::from_vnum(no_stone), None, "{no_stone}");
    }
}

#[test]
fn every_grade_of_every_kind_has_a_box_and_every_deck_six_slots() {
    assert_eq!((first_box_cell(0, 0), first_box_cell(0, 1), first_box_cell(1, 0), first_box_cell(5, 5)), (0, 32, 192, 1120));
    assert_eq!(STONE_INVENTORY_CELL_COUNT, 1152, "the last box ends where the stone inventory ends");
    assert_eq!((worn_stone_place(0, 0).cell, worn_stone_place(0, 5).cell, worn_stone_place(1, 0).cell, worn_stone_place(1, 5).cell), (1112, 1117, 1118, 1123));
    assert_eq!(DragonStone::from_vnum(143_210).unwrap().worn_place(1), ItemPlace { window: 1, cell: 1121 });
    assert!(is_carried(stone_inventory_place(0)) && is_carried(ItemPlace { window: 1, cell: 1079 }));
    // The costume pages lie behind everything worn, and are carried cells again.
    assert!([1170, 1349].into_iter().all(|cell| is_carried(ItemPlace { window: 1, cell }) && !is_worn_stone_place(ItemPlace { window: 1, cell })) && !is_carried(ItemPlace { window: 1, cell: 1158 }));
    assert!(is_worn_stone_place(worn_stone_place(0, 0)) && is_worn_stone_place(worn_stone_place(1, 5)) && !is_worn_stone_place(ItemPlace { window: 1, cell: 1124 }));
    assert!(!is_carried(ItemPlace { window: 1, cell: 1080 }) && !is_carried(worn_stone_place(0, 0)) && !is_carried(ItemPlace { window: 3, cell: 0 }));
}

#[test]
fn an_item_is_to_the_alchemy_what_its_kind_says() {
    let role = |vnum: u32, item_type: u32, sub_type: u32| alchemy_role(vnum, &item(item_type, sub_type, 0), &with_seconds_left(0));
    for (sub_type, material) in [(MATERIAL_DS_REFINE_NORMAL, StrengthMaterial::Normal), (MATERIAL_DS_REFINE_BLESSED, StrengthMaterial::Blessed), (MATERIAL_DS_REFINE_HOLLY, StrengthMaterial::Holy)] {
        assert_eq!(role(100_300, ITEM_MATERIAL, sub_type), AlchemyRole::StrengthMaterial(material));
    }
    assert_eq!(role(100_100, ITEM_EXTRACT, 0), AlchemyRole::StoneTool);
    assert_eq!(role(100_000, ITEM_USE, USE_TIME_CHARGE_PER), AlchemyRole::StoneTool);
    assert_eq!(role(100_002, ITEM_USE, USE_TIME_CHARGE_FIX), AlchemyRole::StoneTool);
    assert_eq!(role(STONE_BONUS_CHANGER_VNUM, ITEM_USE, 0), AlchemyRole::StoneTool);
    for other in [role(27_001, ITEM_USE, 0), role(1, ITEM_MATERIAL, 0), role(1, ITEM_ARMOR, USE_TIME_CHARGE_PER), role(100_000, ITEM_DS, 0)] {
        assert_eq!(other, AlchemyRole::Other);
    }
}

#[test]
fn a_stone_works_until_its_time_is_over() {
    // The table's row stands for all strengths of the stone: the vnum of the item counts, not the row's.
    let role = |limit_kind: u32, seconds: i32| alchemy_role(110_030, &ItemEntry { vnum: 110_000, ..item(ITEM_DS, 0, limit_kind) }, &with_seconds_left(seconds));
    let stone = DragonStone { kind: 0, grade: 0, step: 0, strength: 3 };
    assert_eq!(role(LIMIT_TIMER_BASED_ON_WEAR, 60), AlchemyRole::Stone { stone, has_time_left: true });
    assert_eq!(role(LIMIT_TIMER_BASED_ON_WEAR, 0), AlchemyRole::Stone { stone, has_time_left: false });
    assert_eq!(role(LIMIT_REAL_TIME, -5), AlchemyRole::Stone { stone, has_time_left: false });
    assert_eq!(role(LIMIT_LEVEL, 0), AlchemyRole::Stone { stone, has_time_left: true }, "without a time limit it works for ever");
}

#[test]
fn the_effects_and_commands_of_the_decks_are_the_servers() {
    assert_eq!([540, 541, 542, 543].map(deck_of_affect), [None, Some(0), Some(1), None]);
    assert_eq!((activate_line(1).as_str(), DEACTIVATE_COMMAND), ("/dragon_soul activate 1", "/dragon_soul deactivate"));
}
