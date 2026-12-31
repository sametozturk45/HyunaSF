//! Unit tests of `src/game/src/equipment.rs`; compiled into that module as its `tests` child.

use super::*;
use hyunasf_protocol::generated::tables::ItemLimit;

fn dagger() -> ItemTable {
    ItemTable { kind: ITEM_WEAPON as u8, wear_flags: WEARABLE_WEAPON, anti_flags: ITEM_ANTIFLAG_WARRIOR | ITEM_ANTIFLAG_SURA, ..ItemTable::default() }
}

fn assassin() -> Wearer {
    Wearer { race: 1, level: 10, strength: 4, health: 3, dexterity: 6, intelligence: 3 }
}

#[test]
fn items_go_to_the_cell_of_their_wear_flag() {
    assert_eq!(wear_cell(&dagger()), Some(WEAR_WEAPON));
    let helmet = ItemTable { wear_flags: WEARABLE_HEAD, ..ItemTable::default() };
    assert_eq!(wear_cell(&helmet), Some(WEAR_HEAD));
    assert_eq!(wear_cell(&ItemTable::default()), None);
}

#[test]
fn the_job_and_the_sex_of_the_wearer_decide() {
    assert_eq!(check_wearable(&dagger(), &assassin()), Ok(WEAR_WEAPON));
    let warrior = Wearer { race: 0, ..assassin() };
    assert_eq!(check_wearable(&dagger(), &warrior), Err(WearRefusal::Job));
    let for_men = ItemTable { anti_flags: ITEM_ANTIFLAG_FEMALE, ..dagger() };
    assert_eq!(check_wearable(&for_men, &assassin()), Err(WearRefusal::Sex), "race 1 is a woman");
    assert_eq!(check_wearable(&for_men, &Wearer { race: 5, ..assassin() }), Ok(WEAR_WEAPON), "race 5 is a man");
}

#[test]
fn the_other_sex_is_the_same_class() {
    for race in 0..8 {
        let other = race_of_other_sex(race);
        assert_eq!(CharacterJob::from_race(other), CharacterJob::from_race(race), "{race}");
        assert_ne!(is_male(other), is_male(race), "{race}");
        assert_eq!(race_of_other_sex(other), race);
    }
    assert_eq!((race_of_other_sex(8), race_of_other_sex(200)), (8, 200), "a wolfman stays one");
}

#[test]
fn level_and_attribute_limits_are_checked() {
    let limited = |kind: u32, value: i32| ItemTable { limits: [ItemLimit { kind: kind as u8, value }, ItemLimit::default()], ..dagger() };
    assert_eq!(check_wearable(&limited(LIMIT_LEVEL, 11), &assassin()), Err(WearRefusal::Level));
    assert_eq!(check_wearable(&limited(LIMIT_LEVEL, 10), &assassin()), Ok(WEAR_WEAPON));
    assert_eq!(check_wearable(&limited(LIMIT_DEX, 7), &assassin()), Err(WearRefusal::Dexterity));
    assert_eq!(check_wearable(&limited(LIMIT_STR, 5), &assassin()), Err(WearRefusal::Strength));
    assert_eq!(WearRefusal::Level.info_line(), Some("[LS;462]"));
    assert_eq!(WearRefusal::NotWearable.info_line(), None);
}

fn costume(sub_type: u32, vnum: u32, look_value: i32) -> ItemTable {
    let mut values = [0; 6];
    values[3] = look_value;
    ItemTable { vnum, kind: ITEM_COSTUME as u8, sub_type: sub_type as u8, values, ..ItemTable::default() }
}

#[test]
fn weapons_and_body_armor_change_the_model() {
    let dagger = ItemTable { vnum: 1_000, ..dagger() };
    let body = ItemTable { vnum: 11_200, kind: ITEM_ARMOR as u8, sub_type: 0, ..ItemTable::default() };
    let helmet = ItemTable { vnum: 12_200, kind: ITEM_ARMOR as u8, sub_type: 1, ..ItemTable::default() };
    assert_eq!(visible_parts(&WornLook { body: Some(&body), weapon: Some(&dagger), ..WornLook::default() }, 1, 7), [11_200, 1_000, 7, 0, 0]);
    assert_eq!(visible_parts(&WornLook::default(), 1, 0), [1, 0, 0, 0, 0], "bare: the character's own body, no weapon");
    assert_eq!(visible_parts(&WornLook { body: Some(&helmet), ..WornLook::default() }, 0, 0), [0; 5], "only a body armor is a body");
}

#[test]
fn costumes_go_to_their_own_cells_whatever_their_wear_flag() {
    assert_eq!(wear_cell(&costume(COSTUME_BODY, 41_003, 0)), Some(WEAR_COSTUME_BODY));
    assert_eq!(wear_cell(&costume(COSTUME_HAIR, 45_003, 141)), Some(WEAR_COSTUME_HAIR));
    assert_eq!(wear_cell(&costume(COSTUME_ACCE, 85_001, 0)), Some(WEAR_COSTUME_SASH));
    assert_eq!(wear_cell(&costume(COSTUME_WEAPON, 40_102, 1)), Some(WEAR_COSTUME_WEAPON));
    assert_eq!(wear_cell(&costume(COSTUME_MOUNT, 52_001, 0)), Some(WEAR_COSTUME_MOUNT), "wearing a mount is riding it");
    assert!(is_equipment(&costume(COSTUME_BODY, 41_003, 0)));
    assert_eq!(check_wearable(&ItemTable { anti_flags: ITEM_ANTIFLAG_FEMALE, ..costume(COSTUME_BODY, 41_003, 0) }, &assassin()), Err(WearRefusal::Sex), "a costume asks for job and sex like any other item");
}

#[test]
fn costumes_cover_what_is_worn_under_them() {
    let body = ItemTable { vnum: 11_200, kind: ITEM_ARMOR as u8, sub_type: 0, ..ItemTable::default() };
    let dagger = ItemTable { vnum: 1_000, sub_type: 1, ..dagger() };
    let (outfit, hair, sash, dagger_skin) = (costume(COSTUME_BODY, 41_003, 0), costume(COSTUME_HAIR, 45_003, 141), costume(COSTUME_ACCE, 85_001, 0), costume(COSTUME_WEAPON, 40_102, 1));
    let dressed = WornLook { body: Some(&body), weapon: Some(&dagger), costume_body: Some(&outfit), costume_hair: Some(&hair), costume_sash: Some(&sash), costume_weapon: Some(&dagger_skin) };
    assert_eq!(visible_parts(&dressed, 0, 0), [41_003, 40_102, 0, 141, 85_001], "the hair part is the hair number, the others are item numbers");
    assert_eq!(visible_parts(&WornLook { body: None, ..dressed }, 0, 0)[0], 41_003, "an outfit needs no armor under it");
}

#[test]
fn the_character_list_shows_the_costumes_put_on_last() {
    let chosen = ListedCostumes { body: 49_007, hair: 49_008, weapon: 40_192 };
    let (outfit, hair, skin) = (costume(COSTUME_BODY, 41_003, 0), costume(COSTUME_HAIR, 45_003, 141), costume(COSTUME_WEAPON, 40_102, 1));
    let dressed = chosen.after_wearing(&WornLook { costume_body: Some(&outfit), costume_hair: Some(&hair), costume_weapon: Some(&skin), ..WornLook::default() });
    assert_eq!(dressed, ListedCostumes { body: 41_003, hair: 45_003, weapon: 40_102 }, "item numbers, for the hair too");
    assert_eq!(chosen.after_wearing(&WornLook { costume_hair: Some(&hair), ..WornLook::default() }), ListedCostumes { hair: 45_003, ..chosen }, "each costume on its own");
    // Kept from the original: taking a costume off does not take it out of the list.
    assert_eq!(dressed.after_wearing(&WornLook::default()), dressed);
    // Something that is no costume of the cell's kind changes nothing.
    assert_eq!(chosen.after_wearing(&WornLook { costume_body: Some(&hair), ..WornLook::default() }), chosen);
}

#[test]
fn a_weapon_costume_shows_over_a_weapon_of_its_kind_only() {
    let dagger = ItemTable { vnum: 1_000, sub_type: 1, ..dagger() };
    let sword = ItemTable { vnum: 10, sub_type: 0, ..dagger.clone() };
    let dagger_skin = costume(COSTUME_WEAPON, 40_102, 1);
    assert!(costume_fits_weapon(&dagger_skin, Some(&dagger)));
    assert!(!costume_fits_weapon(&dagger_skin, Some(&sword)));
    assert!(!costume_fits_weapon(&dagger_skin, None), "nothing to dress");
    let with_sword = WornLook { weapon: Some(&sword), costume_weapon: Some(&dagger_skin), ..WornLook::default() };
    assert_eq!(visible_parts(&with_sword, 0, 0)[1], 10, "the skin stays hidden under a weapon of another kind");
    assert_eq!(visible_parts(&WornLook { weapon: None, ..with_sword }, 0, 0)[1], 0);
    assert_eq!(WearRefusal::CostumeWeaponMismatch.info_line(), Some("[LS;1220]"));
}

#[test]
fn unique_items_take_the_unique_cell_and_their_applies_map_to_points() {
    let boots = ItemTable { kind: ITEM_UNIQUE as u8, wear_flags: WEARABLE_UNIQUE, ..ItemTable::default() };
    assert!(is_equipment(&boots));
    assert_eq!(check_wearable(&boots, &assassin()), Ok(WEAR_UNIQUE_FIRST));
    assert_eq!(point_of_item_apply(8), Some(crate::point_types::POINT_MOV_SPEED));
    assert_eq!(point_of_item_apply(250), None);
}

#[test]
fn the_jewels_of_an_accessory_make_its_own_bonuses_stronger_and_are_not_read_as_stones() {
    use hyunasf_protocol::generated::constants::{ARMOR_WRIST, ITEM_METIN};
    use hyunasf_protocol::generated::tables::ItemApply;
    let mut applies = [ItemApply::default(), ItemApply::default(), ItemApply::default()];
    applies[0] = ItemApply { kind: APPLY_MAX_HP as u8, value: 100 };
    let bracelet = ItemTable { vnum: 14000, kind: ITEM_ARMOR as u8, sub_type: ARMOR_WRIST as u8, applies, ..ItemTable::default() };
    // An item whose vnum is the seconds left in socket 2: a stone that must not count.
    let mut stone_applies = [ItemApply::default(), ItemApply::default(), ItemApply::default()];
    stone_applies[0] = ItemApply { kind: APPLY_MAX_HP as u8, value: 999 };
    let stone = ItemTable { vnum: 3600, kind: ITEM_METIN as u8, applies: stone_applies, ..ItemTable::default() };
    let tables = BootTables { items: [(14000, bracelet.clone()), (3600, stone)].into(), ..BootTables::default() };
    let worn = PlayerItem { vnum: 14000, count: 1, sockets: [2, 3, 3600, 0, 0, 0], ..PlayerItem::default() };
    assert_eq!(worn_item_bonuses(&worn, &bracelet, &tables), vec![(crate::point_types::POINT_MAX_HP, 120)], "two jewels: 20% more, and no stone");
}

/// `docs/plans/apply-random.md`, rule 4: a random slot gives what this item rolled, like any bonus of its kind (the
/// jewels of an accessory make it stronger too); the group number of the row gives nothing by itself.
#[test]
fn a_random_slot_gives_the_rolled_bonus_and_the_jewels_make_it_stronger() {
    use crate::item_apply_random::RandomApply;
    use crate::point_types::{POINT_ATTBONUS_STONE, POINT_HIT_PCT, POINT_MAX_HP, POINT_SUNGMA_STR};
    use hyunasf_protocol::apply_types::{APPLY_ATTBONUS_STONE, APPLY_HIT_PCT, APPLY_RANDOM, APPLY_SUNGMA_STR};
    use hyunasf_protocol::generated::constants::ARMOR_WRIST;
    use hyunasf_protocol::generated::tables::ItemApply;
    let random = |group: i32| ItemApply { kind: APPLY_RANDOM as u8, value: group };
    let bracelet = ItemTable { vnum: 14580, kind: ITEM_ARMOR as u8, sub_type: ARMOR_WRIST as u8, applies: [random(5), random(6), ItemApply { kind: APPLY_MAX_HP as u8, value: 100 }], ..ItemTable::default() };
    let tables = BootTables { items: [(14580, bracelet.clone())].into(), ..BootTables::default() };
    let rolled = [RandomApply { kind: APPLY_HIT_PCT as u8, value: 10, path: 2 }, RandomApply::default(), RandomApply::default()];
    let bare = PlayerItem { vnum: 14580, count: 1, ..PlayerItem::default() };
    let mut rolled_bracelet = bare.clone();
    item_apply_random::set_rolled(&mut rolled_bracelet, &rolled);
    assert_eq!(worn_item_bonuses(&rolled_bracelet, &bracelet, &tables), vec![(POINT_HIT_PCT, 10), (POINT_MAX_HP, 100)], "the unrolled second slot gives nothing");
    let jeweled = PlayerItem { sockets: [2, 3, 0, 0, 0, 0], ..rolled_bracelet.clone() };
    assert_eq!(worn_item_bonuses(&jeweled, &bracelet, &tables), vec![(POINT_HIT_PCT, 12), (POINT_MAX_HP, 120)]);
    assert_eq!(worn_item_bonuses(&bare, &bracelet, &tables), vec![(POINT_MAX_HP, 100)], "an item made before rolling existed");

    assert_eq!(point_of_item_apply(APPLY_ATTBONUS_STONE as u8), Some(POINT_ATTBONUS_STONE));
    assert_eq!(point_of_item_apply(APPLY_SUNGMA_STR as u8), Some(POINT_SUNGMA_STR));
    assert_eq!(point_of_item_apply(APPLY_RANDOM as u8), None, "the group number is no bonus");
}

/// Bonuses that were worn without doing anything before F4.22, by their numbers in the item tables.
#[test]
fn the_bonuses_of_hits_and_resistances_reach_their_points() {
    use crate::point_types::*;
    let expected = [
        (13, POINT_STUN_PCT),
        (14, POINT_SLOW_PCT),
        (41, POINT_POISON_REDUCE),
        (49, POINT_IMMUNE_SLOW),
        (92, POINT_BLEEDING_REDUCE),
        (93, POINT_BLEEDING_PCT),
        (23, POINT_STEAL_HP),
        (24, POINT_STEAL_SP),
        (25, POINT_MANA_BURN_PCT),
        (29, POINT_RESIST_SWORD),
        (30, POINT_RESIST_TWOHAND),
        (31, POINT_RESIST_DAGGER),
        (32, POINT_RESIST_BELL),
        (33, POINT_RESIST_FAN),
        (37, POINT_RESIST_MAGIC),
        (45, POINT_ITEM_DROP_BONUS),
        (48, POINT_IMMUNE_STUN),
    ];
    for (apply, point) in expected {
        assert_eq!(point_of_item_apply(apply), Some(point), "apply {apply}");
    }
}

#[test]
fn a_timed_item_is_over_at_its_moment_and_one_without_a_moment_has_not_started() {
    let mut quiver = ItemTable { kind: ITEM_WEAPON as u8, ..ItemTable::default() };
    quiver.limits[1] = ItemLimit { kind: LIMIT_REAL_TIME as u8, value: 86_400 };
    let ends_at = |moment: i32| PlayerItem { sockets: [moment, 0, 0, 0, 0, 0], ..PlayerItem::default() };
    assert!(!real_time_is_over(&ends_at(1_000), &quiver, 999));
    assert!(real_time_is_over(&ends_at(1_000), &quiver, 1_000));
    assert!(!real_time_is_over(&ends_at(0), &quiver, 1_000));
    assert!(!real_time_is_over(&ends_at(1_000), &ItemTable::default(), 2_000), "an item without a time limit has other things in its sockets");
}
