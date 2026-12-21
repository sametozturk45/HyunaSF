//! Unit tests of `src/game/src/item_attributes.rs`; compiled into that module as its `tests` child.

use hyunasf_protocol::generated::constants::{APPLY_ATT_SPEED, APPLY_CON, APPLY_DEX, APPLY_INT, APPLY_MAX_HP, APPLY_MAX_SP, APPLY_STR, ARMOR_BODY, ITEM_COSTUME, ITEM_USE, WEAPON_SWORD};
use hyunasf_protocol::generated::tables::{ItemApply, ItemLimit};

use super::*;

const WEAPON_SET: usize = ATTRIBUTE_SET_WEAPON as usize;
const BODY_SET: usize = ATTRIBUTE_SET_BODY as usize;
const PLAIN_CHANGE_SCROLL: u32 = 71084;
const PLAIN_ADD_SCROLL: u32 = 71085;

/// A bonus row: `max_levels` are (attribute set, highest level) pairs.
fn row(apply: u32, prob: u32, max_levels: &[(usize, u8)]) -> ItemAttrTable {
    let mut max_level_by_set = [0; 15];
    for (set, level) in max_levels {
        max_level_by_set[*set] = *level;
    }
    ItemAttrTable { apply_index: apply, prob, values: [10, 20, 30, 40, 50], max_level_by_set, ..ItemAttrTable::default() }
}

/// Seven bonuses every weapon can get up to level 5; MAX_SP only on body armors.
fn table() -> AttributeTable {
    let weapon_bonuses = [APPLY_MAX_HP, APPLY_STR, APPLY_DEX, APPLY_CON, APPLY_INT, APPLY_ATT_SPEED, 80];
    let mut rows: Vec<ItemAttrTable> = weapon_bonuses.iter().map(|apply| row(*apply, 10, &[(WEAPON_SET, 5), (BODY_SET, 5)])).collect();
    rows.push(row(APPLY_MAX_SP, 10, &[(BODY_SET, 5)]));
    AttributeTable::new(rows)
}

fn sword() -> ItemTable {
    ItemTable { vnum: 19, kind: ITEM_WEAPON as u8, sub_type: WEAPON_SWORD as u8, ..ItemTable::default() }
}

fn sword_of_level(level: i32) -> ItemTable {
    let mut limits = [ItemLimit::default(), ItemLimit::default()];
    limits[0] = ItemLimit { kind: LIMIT_LEVEL as u8, value: level };
    ItemTable { limits, ..sword() }
}

fn with_bonuses(applies: &[u32]) -> PlayerItem {
    let mut item = PlayerItem { vnum: 19, count: 1, ..PlayerItem::default() };
    for (slot, apply) in applies.iter().enumerate() {
        item.attr[slot] = PlayerItemAttribute { kind: *apply as u8, value: 5 };
    }
    item
}

fn applies_of(attributes: &[PlayerItemAttribute]) -> Vec<u32> {
    attributes.iter().take(NORMAL_ATTRIBUTE_SLOTS).filter(|attribute| attribute.kind != 0).map(|attribute| u32::from(attribute.kind)).collect()
}

#[test]
fn weapons_and_armors_have_an_attribute_set_but_arrows_costumes_and_potions_do_not() {
    assert_eq!(attribute_set(&sword()), Some(WEAPON_SET));
    assert_eq!(attribute_set(&ItemTable { kind: ITEM_ARMOR as u8, sub_type: ARMOR_BODY as u8, ..ItemTable::default() }), Some(BODY_SET));
    assert_eq!(attribute_set(&ItemTable { kind: ITEM_ARMOR as u8, sub_type: ARMOR_GLOVE as u8, ..ItemTable::default() }), Some(ATTRIBUTE_SET_GLOVE as usize));
    assert_eq!(attribute_set(&ItemTable { kind: ITEM_WEAPON as u8, sub_type: WEAPON_ARROW as u8, ..ItemTable::default() }), None);
    assert_eq!(attribute_set(&ItemTable { kind: ITEM_WEAPON as u8, sub_type: WEAPON_QUIVER as u8, ..ItemTable::default() }), None);
    assert_eq!(attribute_set(&ItemTable { kind: ITEM_COSTUME as u8, ..ItemTable::default() }), None);
    assert_eq!(attribute_set(&ItemTable { kind: ITEM_USE as u8, ..ItemTable::default() }), None);
}

#[test]
fn the_bonus_count_stops_at_the_first_empty_slot_and_ignores_the_rare_slots() {
    let mut item = with_bonuses(&[APPLY_STR, APPLY_DEX]);
    item.attr[3] = PlayerItemAttribute { kind: APPLY_INT as u8, value: 1 };
    item.attr[5] = PlayerItemAttribute { kind: APPLY_CON as u8, value: 1 };
    assert_eq!(attribute_count(&item.attr), 2);
}

#[test]
fn the_table_leaves_out_unknown_applies_and_a_later_row_replaces_an_earlier_one() {
    let table = AttributeTable::new([row(APPLY_STR, 1, &[]), row(APPLY_STR, 7, &[]), row(MAX_APPLY_NUM, 5, &[])]);
    assert_eq!(table.len(), 1);
    assert_eq!(table.row(APPLY_STR).map(|row| row.prob), Some(7));
}

#[test]
fn a_drawn_bonus_is_capped_at_the_highest_level_of_its_kind_of_item() {
    let table = AttributeTable::new([row(APPLY_STR, 10, &[(WEAPON_SET, 2)])]);
    let mut attributes = with_bonuses(&[]).attr;
    put_attribute_with_level(&mut attributes, &sword(), &table, 5, &mut fastrand::Rng::with_seed(1));
    assert_eq!(attributes[0], PlayerItemAttribute { kind: APPLY_STR as u8, value: 20 });
}

#[test]
fn a_bonus_the_item_or_its_table_row_already_has_is_never_drawn() {
    let table = AttributeTable::new([row(APPLY_STR, 10, &[(WEAPON_SET, 5)]), row(APPLY_DEX, 10, &[(WEAPON_SET, 5)]), row(APPLY_INT, 10, &[(WEAPON_SET, 5)])]);
    let mut applies = [ItemApply::default(), ItemApply::default(), ItemApply::default()];
    applies[0] = ItemApply { kind: APPLY_DEX as u8, value: 3 };
    let proto = ItemTable { applies, ..sword() };
    for seed in 0..50 {
        let mut attributes = with_bonuses(&[APPLY_STR]).attr;
        put_attribute_with_level(&mut attributes, &proto, &table, 1, &mut fastrand::Rng::with_seed(seed));
        assert_eq!(applies_of(&attributes), vec![APPLY_STR, APPLY_INT]);
    }
}

#[test]
fn nothing_is_put_when_no_bonus_is_left_or_the_level_is_past_the_fifth() {
    let table = AttributeTable::new([row(APPLY_STR, 10, &[(WEAPON_SET, 5)])]);
    let mut attributes = with_bonuses(&[APPLY_STR]).attr;
    put_attribute_with_level(&mut attributes, &sword(), &table, 1, &mut fastrand::Rng::with_seed(1));
    assert_eq!(applies_of(&attributes), vec![APPLY_STR]);
    let mut attributes = with_bonuses(&[]).attr;
    put_attribute_with_level(&mut attributes, &sword(), &table, 6, &mut fastrand::Rng::with_seed(1));
    assert!(applies_of(&attributes).is_empty());
}

#[test]
fn a_bonus_only_body_armors_get_is_never_put_on_a_weapon() {
    for seed in 0..100 {
        let mut attributes = with_bonuses(&[]).attr;
        alter_to_magic_item(&mut attributes, &sword(), &table(), &mut fastrand::Rng::with_seed(seed));
        assert!(!applies_of(&attributes).contains(&APPLY_MAX_SP));
    }
}

#[test]
fn changing_draws_as_many_new_bonuses_as_there_were_and_keeps_the_rare_slots() {
    let mut item = with_bonuses(&[APPLY_STR, APPLY_DEX, APPLY_INT]);
    let rare = PlayerItemAttribute { kind: APPLY_CON as u8, value: 9 };
    item.attr[5] = rare.clone();
    for seed in 0..50 {
        let outcome = use_scroll(AttributeScroll::Change, PLAIN_CHANGE_SCROLL, &item, &sword(), &table(), &mut fastrand::Rng::with_seed(seed)).unwrap();
        assert_eq!(outcome.line, CHANGED_LINE);
        assert!(outcome.used_up);
        assert_eq!(attribute_count(&outcome.attributes), 3);
        assert_eq!(outcome.attributes[5], rare);
        // Every value is the value of a level the change table can give (level 1 has no chance).
        assert!(outcome.attributes.iter().take(3).all(|attribute| [20, 30, 40, 50].contains(&attribute.value)));
    }
}

#[test]
fn the_green_change_scroll_can_lose_bonuses_but_never_gains_any() {
    let item = with_bonuses(&[APPLY_STR, APPLY_DEX, APPLY_INT]);
    let counts: Vec<usize> = (0..200)
        .map(|seed| attribute_count(&use_scroll(AttributeScroll::ChangeWithLevels, 72346, &item, &sword(), &table(), &mut fastrand::Rng::with_seed(seed)).unwrap().attributes))
        .collect();
    assert!(counts.iter().all(|count| *count <= 3));
    assert!(counts.iter().any(|count| *count < 3));
}

#[test]
fn an_item_with_an_addon_type_gets_its_two_damage_bonuses_first_when_changed() {
    let proto = ItemTable { addon_type: -1, ..sword() };
    let item = with_bonuses(&[APPLY_STR, APPLY_DEX, APPLY_INT]);
    for seed in 0..50 {
        let outcome = use_scroll(AttributeScroll::Change, PLAIN_CHANGE_SCROLL, &item, &proto, &table(), &mut fastrand::Rng::with_seed(seed)).unwrap();
        let applies = applies_of(&outcome.attributes);
        // A damage bonus of 0 is not put (a bonus needs a value), but the two are never both 0.
        assert!([APPLY_NORMAL_HIT_DAMAGE_BONUS, APPLY_SKILL_DAMAGE_BONUS].contains(&applies[0]));
        assert!(applies.len() >= 3);
    }
}

#[test]
fn the_addon_bonuses_stay_within_their_bounds() {
    for seed in 0..500 {
        let mut attributes = with_bonuses(&[]).attr;
        apply_addon(&mut attributes, &sword(), &mut fastrand::Rng::with_seed(seed));
        // A bonus whose value came out 0 is not put at all.
        let value_of = |apply: u32| attributes.iter().find(|attribute| u32::from(attribute.kind) == apply).map(|attribute| i32::from(attribute.value));
        let skill = value_of(APPLY_SKILL_DAMAGE_BONUS).unwrap_or(0);
        assert!((-30..=30).contains(&skill));
        if let Some(normal) = value_of(APPLY_NORMAL_HIT_DAMAGE_BONUS) {
            assert!(normal > -2 * skill && normal <= -2 * skill + 20);
        }
    }
}

#[test]
fn an_item_without_bonuses_or_without_an_attribute_set_cannot_be_changed() {
    let no_bonus = use_scroll(AttributeScroll::Change, PLAIN_CHANGE_SCROLL, &with_bonuses(&[]), &sword(), &table(), &mut fastrand::Rng::with_seed(1));
    assert_eq!(no_bonus, Err(Some(NO_BONUS_LINE)));
    let arrow = ItemTable { sub_type: WEAPON_ARROW as u8, ..sword() };
    assert_eq!(use_scroll(AttributeScroll::Change, PLAIN_CHANGE_SCROLL, &with_bonuses(&[APPLY_STR]), &arrow, &table(), &mut fastrand::Rng::with_seed(1)), Err(Some(NOT_FOR_THIS_ITEM_LINE)));
    let costume = ItemTable { kind: ITEM_COSTUME as u8, ..sword() };
    assert_eq!(use_scroll(AttributeScroll::Add, PLAIN_ADD_SCROLL, &with_bonuses(&[]), &costume, &table(), &mut fastrand::Rng::with_seed(1)), Err(Some(NOT_FOR_THIS_ITEM_LINE)));
}

#[test]
fn the_dragon_soul_change_scroll_does_nothing_on_a_weapon() {
    let outcome = use_scroll(AttributeScroll::Change, DRAGON_SOUL_CHANGE_SCROLL_VNUM, &with_bonuses(&[APPLY_STR]), &sword(), &table(), &mut fastrand::Rng::with_seed(1));
    assert_eq!(outcome, Err(Some(NOT_FOR_THIS_ITEM_LINE)));
}

#[test]
fn beginner_scrolls_only_work_on_weapons_and_body_armors_up_to_level_40() {
    let item = with_bonuses(&[APPLY_STR]);
    let random = &mut fastrand::Rng::with_seed(1);
    assert!(use_scroll(AttributeScroll::Change, BEGINNER_CHANGE_SCROLL_VNUMS[0], &item, &sword_of_level(40), &table(), random).is_ok());
    assert_eq!(use_scroll(AttributeScroll::Change, BEGINNER_CHANGE_SCROLL_VNUMS[0], &item, &sword_of_level(41), &table(), random), Err(Some(BEGINNER_SCROLL_REFUSED_LINE)));
    assert_eq!(use_scroll(AttributeScroll::Add, BEGINNER_ADD_SCROLL_VNUMS[1], &item, &sword_of_level(55), &table(), random), Err(Some(BEGINNER_SCROLL_REFUSED_LINE)));
    let helmet = ItemTable { kind: ITEM_ARMOR as u8, sub_type: ARMOR_HEAD as u8, ..ItemTable::default() };
    assert_eq!(use_scroll(AttributeScroll::Add, BEGINNER_ADD_SCROLL_VNUMS[0], &item, &helmet, &table(), random), Err(Some(BEGINNER_SCROLL_REFUSED_LINE)));
}

#[test]
fn the_first_bonus_is_always_added_and_the_add_scroll_stops_at_four() {
    for seed in 0..20 {
        let outcome = use_scroll(AttributeScroll::Add, PLAIN_ADD_SCROLL, &with_bonuses(&[]), &sword(), &table(), &mut fastrand::Rng::with_seed(seed)).unwrap();
        assert_eq!((outcome.line, attribute_count(&outcome.attributes), outcome.used_up), (ADDED_LINE, 1, true));
    }
    let four = with_bonuses(&[APPLY_STR, APPLY_DEX, APPLY_INT, APPLY_CON]);
    assert_eq!(use_scroll(AttributeScroll::Add, PLAIN_ADD_SCROLL, &four, &sword(), &table(), &mut fastrand::Rng::with_seed(1)), Err(Some(USE_BLESSING_MARBLE_LINE)));
}

#[test]
fn a_failed_add_keeps_the_bonuses_but_uses_the_scroll_up() {
    let three = with_bonuses(&[APPLY_STR, APPLY_DEX, APPLY_INT]);
    let outcomes: Vec<ScrollOutcome> = (0..100).map(|seed| use_scroll(AttributeScroll::Add, PLAIN_ADD_SCROLL, &three, &sword(), &table(), &mut fastrand::Rng::with_seed(seed)).unwrap()).collect();
    let failed = outcomes.iter().find(|outcome| outcome.line == NOT_ADDED_LINE).expect("half of the adds on three bonuses fail");
    assert_eq!((&failed.attributes, failed.used_up), (&three.attr, true));
    let added = outcomes.iter().find(|outcome| outcome.line == ADDED_LINE).expect("half of them work");
    assert_eq!(attribute_count(&added.attributes), 4);
}

#[test]
fn the_blessing_marble_only_takes_an_item_with_exactly_four_bonuses() {
    let random = &mut fastrand::Rng::with_seed(1);
    let three = with_bonuses(&[APPLY_STR, APPLY_DEX, APPLY_INT]);
    assert_eq!(use_scroll(AttributeScroll::AddFifth, 70024, &three, &sword(), &table(), random), Err(Some(MARBLE_NEEDS_FOUR_LINE)));
    let five = with_bonuses(&[APPLY_STR, APPLY_DEX, APPLY_INT, APPLY_CON, APPLY_MAX_HP]);
    assert_eq!(use_scroll(AttributeScroll::AddFifth, 70024, &five, &sword(), &table(), random), Err(Some(FULL_LINE)));
    let four = with_bonuses(&[APPLY_STR, APPLY_DEX, APPLY_INT, APPLY_CON]);
    let outcome = use_scroll(AttributeScroll::AddFifth, 70024, &four, &sword(), &table(), random).unwrap();
    assert!(outcome.used_up);
    assert_eq!(attribute_count(&outcome.attributes), if outcome.line == ADDED_LINE { 5 } else { 4 });
}

#[test]
fn the_scroll_kind_comes_from_the_use_sub_type() {
    let scroll = |sub_type: u32| ItemTable { kind: ITEM_USE as u8, sub_type: sub_type as u8, ..ItemTable::default() };
    assert_eq!(attribute_scroll(&scroll(USE_CHANGE_ATTRIBUTE)), Some(AttributeScroll::Change));
    assert_eq!(attribute_scroll(&scroll(USE_CHANGE_ATTRIBUTE2)), Some(AttributeScroll::ChangeWithLevels));
    assert_eq!(attribute_scroll(&scroll(USE_ADD_ATTRIBUTE)), Some(AttributeScroll::Add));
    assert_eq!(attribute_scroll(&scroll(USE_ADD_ATTRIBUTE2)), Some(AttributeScroll::AddFifth));
    assert_eq!(attribute_scroll(&sword()), None);
}

#[test]
fn a_new_magic_weapon_gets_one_to_three_different_bonuses() {
    for seed in 0..200 {
        let mut attributes = with_bonuses(&[]).attr;
        alter_to_magic_item(&mut attributes, &sword(), &table(), &mut fastrand::Rng::with_seed(seed));
        let applies = applies_of(&attributes);
        assert!((1..=3).contains(&applies.len()));
        let mut unique = applies.clone();
        unique.sort_unstable();
        unique.dedup();
        assert_eq!(unique.len(), applies.len());
    }
}

#[test]
fn every_new_item_with_an_addon_type_gets_its_damage_bonuses_but_only_a_magic_chance_adds_more() {
    let proto = ItemTable { addon_type: -1, alter_to_magic_item_pct: 100, ..sword() };
    for seed in 0..50 {
        let mut plain = with_bonuses(&[]).attr;
        bless_new_item(&mut plain, &proto, &table(), NewItemBonuses::Addon, &mut fastrand::Rng::with_seed(seed));
        let applies = applies_of(&plain);
        assert!(!applies.is_empty() && applies.iter().all(|apply| [APPLY_NORMAL_HIT_DAMAGE_BONUS, APPLY_SKILL_DAMAGE_BONUS].contains(apply)), "{applies:?}");
        let mut magic = with_bonuses(&[]).attr;
        bless_new_item(&mut magic, &proto, &table(), NewItemBonuses::AddonAndMagic, &mut fastrand::Rng::with_seed(seed));
        assert!(applies_of(&magic).iter().any(|apply| ![APPLY_NORMAL_HIT_DAMAGE_BONUS, APPLY_SKILL_DAMAGE_BONUS].contains(apply)), "a 100% magic item gets a drawn bonus");
    }
}

#[test]
fn an_item_without_magic_chance_stays_plain_even_when_it_may_come_out_magic() {
    for seed in 0..50 {
        let mut attributes = with_bonuses(&[]).attr;
        bless_new_item(&mut attributes, &sword(), &table(), NewItemBonuses::AddonAndMagic, &mut fastrand::Rng::with_seed(seed));
        assert!(applies_of(&attributes).is_empty());
    }
}

#[test]
fn a_loaded_always_magic_item_without_bonuses_gets_them_once() {
    let proto = ItemTable { alter_to_magic_item_pct: 100, ..sword() };
    let random = &mut fastrand::Rng::with_seed(3);
    let mut attributes = with_bonuses(&[]).attr;
    assert!(complete_always_magic_item(&mut attributes, &proto, &table(), random));
    let first = attributes.clone();
    assert!(!complete_always_magic_item(&mut attributes, &proto, &table(), random), "an item with bonuses keeps them");
    assert_eq!(attributes, first);
    let mut sometimes_magic = with_bonuses(&[]).attr;
    assert!(!complete_always_magic_item(&mut sometimes_magic, &ItemTable { alter_to_magic_item_pct: 99, ..sword() }, &table(), random));
}
