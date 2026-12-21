//! Unit tests of `src/game/src/refine.rs`; compiled into that module as its `tests` child.

use hyunasf_protocol::generated::constants::{ARMOR_NECK, ITEM_MATERIAL, LIMIT_LEVEL};
use hyunasf_protocol::generated::tables::{ItemIDRangeTable, ItemLimit, PlayerItemAttribute, PlayerTable, RefineMaterial};
use std::collections::HashMap;

use hyunasf_protocol::wire::FixedCString;

use super::*;

const SWORD_0: u32 = 10;
const SWORD_1: u32 = 11;
const SWORD_2: u32 = 12;
const SHIELD: u32 = 13000;
const SPECIAL_ITEM: u32 = 50000;
const MATERIAL: u32 = 30053;
const BLESSING_SCROLL: u32 = 25040;
const MAGIC_METAL: u32 = 25041;
const WAR_GOD_SCROLL: u32 = 72306;
const MEMO_SCROLL: u32 = 72309;
const STONE_3: u32 = 28330;
const STONE_4: u32 = 28430;
const LOW_POTION: u32 = 56001;

/// Recipe 1 (+0 to +1): 600 gold, two materials. Recipe 2 (+1 to +2): 1200 gold, nothing else.
fn recipe(id: u32, cost: i32, prob: i32, materials: &[(u32, i32)]) -> RefineTable {
    let mut table = RefineTable { id, cost, prob, material_count: materials.len() as i16, ..RefineTable::default() };
    for (index, (vnum, count)) in materials.iter().enumerate() {
        table.materials[index] = RefineMaterial { vnum: *vnum, count: *count };
    }
    table
}

fn item(vnum: u32, name: &str, kind: u32, refined_vnum: u32, refine_set: u16) -> ItemTable {
    ItemTable { vnum, name: FixedCString::from_text(name), kind: kind as u8, refined_vnum, refine_set, size: 1, ..ItemTable::default() }
}

fn scroll(vnum: u32, scroll_kind: i32, grade: i32) -> ItemTable {
    let mut values = [0; 6];
    values[0] = scroll_kind;
    values[1] = grade;
    ItemTable { sub_type: USE_TUNING as u8, values, flags: hyunasf_protocol::generated::constants::ITEM_FLAG_STACKABLE, ..item(vnum, "Scroll", ITEM_USE, 0, 0) }
}

fn tables_with(first_prob: i32) -> BootTables {
    let mut shield = item(SHIELD, "Shield+0", ITEM_ARMOR, 13001, 1);
    shield.sub_type = ARMOR_SHIELD as u8;
    let items = [
        item(SWORD_0, "Sword+0", ITEM_WEAPON, SWORD_1, 1),
        item(SWORD_1, "Sword+1", ITEM_WEAPON, SWORD_2, 2),
        item(SWORD_2, "Sword+2", ITEM_WEAPON, 0, 0),
        shield,
        item(13001, "Shield+1", ITEM_ARMOR, 0, 0),
        item(SPECIAL_ITEM, "Ring+0", ITEM_ARMOR, 50001, 600),
        item(50001, "Ring+1", ITEM_ARMOR, 0, 0),
        item(MATERIAL, "Material", ITEM_MATERIAL, 0, 0),
        item(LOW_POTION, "Potion", ITEM_MATERIAL, 0, 0),
        scroll(BLESSING_SCROLL, scroll_kind::BLESSING, 0),
        scroll(MAGIC_METAL, scroll_kind::MAGIC_METAL, 0),
        scroll(WAR_GOD_SCROLL, scroll_kind::WAR_GOD, 0),
        scroll(MEMO_SCROLL, scroll_kind::MEMO, 1),
        ItemTable { flags: hyunasf_protocol::generated::constants::ITEM_FLAG_STACKABLE, ..item(STONE_3, "Stone+3", ITEM_METIN, STONE_4, 3) },
        item(STONE_4, "Stone+4", ITEM_METIN, 0, 0),
    ];
    let mut refined_from = HashMap::new();
    for item in items.iter().filter(|item| item.refined_vnum != 0) {
        refined_from.entry(item.refined_vnum).or_insert(item.vnum);
    }
    let refines = [recipe(1, 600, first_prob, &[(MATERIAL, 2)]), recipe(2, 1200, 100, &[]), recipe(3, 100, first_prob, &[])];
    BootTables { items: items.into_iter().map(|item| (item.vnum, item)).collect(), refines: refines.into_iter().map(|refine| (refine.id, refine)).collect(), refined_from, ..BootTables::default() }
}

fn player(gold: i32) -> PlayerCharacter {
    PlayerCharacter::new(1, PlayerTable { id: 7, gold, level: 30, ..PlayerTable::default() }, 1)
}

fn carried(id: u32, cell: u16, vnum: u32, count: u32) -> PlayerItem {
    PlayerItem { id, window: WINDOW_INVENTORY, pos: cell, vnum, count, owner: 7, ..PlayerItem::default() }
}

fn item_ids() -> ItemIdAllocator {
    let ids = ItemIdAllocator::default();
    ids.set_range(&ItemIDRangeTable { min: 1000, max: 1999, usable_item_id_min: 1000 });
    ids
}

fn request(cell: u16, kind: u32) -> RefineRequest {
    RefineRequest { cell, kind: kind as u8, potions: [false; 3], potion_total: 0, reopen: false }
}

/// A player with a +0 sword in cell 0 (two stones, one broken piece, a bonus) and two materials in cell 1.
fn player_with_sword(gold: i32) -> PlayerCharacter {
    let mut character = player(gold);
    let mut sword = carried(1, 0, SWORD_0, 1);
    sword.sockets = [28030, BROKEN_STONE_VNUM as i32, 28031, 0, 0, 0];
    sword.attr[0] = PlayerItemAttribute { kind: 1, value: 500 };
    character.inventory.put(sword);
    character.inventory.put(carried(2, 1, MATERIAL, 2));
    character
}

fn blacksmith_window(character: &PlayerCharacter, tables: &BootTables) -> RefineWindow {
    offer(character, 0, REFINE_TYPE_NORMAL as u8, None, tables).unwrap().1
}

fn has_chat(change: &ItemChange, text: &str) -> bool {
    change.packets.iter().any(|packet| packet.windows(text.len()).any(|window| window == text.as_bytes()))
}

fn has_close(change: &ItemChange) -> bool {
    change.packets.iter().any(|packet| *packet == close_packet())
}

#[test]
fn the_grade_is_the_number_after_the_last_plus_of_the_name() {
    let named = |name: &str| ItemTable { name: FixedCString::from_text(name), ..ItemTable::default() };
    assert_eq!(refine_level(&named("Sword+7")), 7);
    assert_eq!(refine_level(&named("A+1 Sword+12")), 12);
    assert_eq!(refine_level(&named("Sword")), 0);
    assert_eq!(refine_level(&named("Sword+")), 0);
}

#[test]
fn each_blacksmith_takes_its_own_items() {
    let tables = tables_with(100);
    let proto = |vnum: u32| tables.item(vnum).unwrap();
    assert_eq!(blacksmith_answer(BLACKSMITH_NPC, proto(SWORD_0)), BlacksmithAnswer::Offers(REFINE_TYPE_NORMAL as u8));
    assert_eq!(blacksmith_answer(BLACKSMITH_NPC, proto(SWORD_2)), BlacksmithAnswer::Ignores, "nothing to refine into");
    assert_eq!(blacksmith_answer(BLACKSMITH_NPC, proto(SPECIAL_ITEM)), BlacksmithAnswer::Ignores, "the special sets go to the other blacksmith");
    assert_eq!(blacksmith_answer(SPECIAL_BLACKSMITH_NPC, proto(SPECIAL_ITEM)), BlacksmithAnswer::Offers(REFINE_TYPE_NORMAL as u8));
    assert_eq!(blacksmith_answer(SPECIAL_BLACKSMITH_NPC, proto(50001)), BlacksmithAnswer::Ignores, "a special set of 0 is no special set");
    assert_eq!(blacksmith_answer(GUILD_WEAPON_BLACKSMITH_NPC, proto(SHIELD)), BlacksmithAnswer::Ignores);
    assert_eq!(blacksmith_answer(GUILD_ARMOR_BLACKSMITH_NPC, proto(SHIELD)), BlacksmithAnswer::Offers(REFINE_TYPE_NORMAL as u8));
    assert_eq!(blacksmith_answer(DEMON_TOWER_WEAPON_BLACKSMITH_NPC, proto(SWORD_0)), BlacksmithAnswer::Offers(REFINE_TYPE_MONEY_ONLY as u8));
    assert_eq!(blacksmith_answer(9001, proto(SWORD_0)), BlacksmithAnswer::NotABlacksmith);
}

#[test]
fn a_special_set_without_a_next_grade_is_refused_with_a_line() {
    let special_without_next = ItemTable { refined_vnum: 0, ..item(1, "Thing+0", ITEM_ARMOR, 0, 600) };
    assert_eq!(blacksmith_answer(SPECIAL_BLACKSMITH_NPC, &special_without_next), BlacksmithAnswer::Refuses(CANNOT_IMPROVE_LINE));
}

#[test]
fn a_scroll_offers_its_own_kind_of_refine() {
    let tables = tables_with(100);
    let proto = |vnum: u32| tables.item(vnum).unwrap();
    assert_eq!(scroll_answer(proto(BLESSING_SCROLL), proto(SWORD_0)), Ok(REFINE_TYPE_SCROLL as u8));
    assert_eq!(scroll_answer(proto(MAGIC_METAL), proto(SWORD_0)), Ok(REFINE_TYPE_HYUNIRON as u8));
    assert_eq!(scroll_answer(proto(WAR_GOD_SCROLL), proto(SWORD_0)), Ok(REFINE_TYPE_MUSIN as u8));
    let refusing = item(1, "Thing+0", ITEM_WEAPON, 2, SCROLL_REFUSING_REFINE_SET);
    assert_eq!(scroll_answer(proto(BLESSING_SCROLL), &refusing), Err(None));
    let black_dragon = scroll(BLACK_DRAGON_STONE_SCROLL_VNUM, scroll_kind::BLACK_DRAGON, 0);
    assert_eq!(scroll_answer(&black_dragon, proto(SWORD_0)), Err(None), "the black dragon scroll is for its own set");
    let dragon_set = item(1, "Thing+4", ITEM_METIN, 2, BLACK_DRAGON_REFINE_SET);
    assert_eq!(scroll_answer(&black_dragon, &dragon_set), Ok(REFINE_TYPE_BDRAGON as u8));
    assert_eq!(scroll_answer(proto(BLESSING_SCROLL), proto(STONE_4)), Err(Some(NOT_THIS_WAY_LINE)), "a +4 stone takes the black dragon scroll only");
}

#[test]
fn a_refined_item_keeps_its_stones_and_bonuses_but_not_broken_pieces() {
    let tables = tables_with(100);
    let weapon = PlayerItem { sockets: [28030, BROKEN_STONE_VNUM as i32, 28031, 0, 0, 0], ..PlayerItem::default() };
    assert_eq!(carried_sockets(&weapon, tables.item(SWORD_0).unwrap(), [0; 6]), [28030, 28031, 1, 0, 0, 0]);
    assert_eq!(carried_sockets(&weapon, tables.item(SWORD_0).unwrap(), [1, 1, 1, 1, 0, 0]), [28030, 28031, 1, 1, 0, 0], "the next grade keeps the sockets it is made with");
    let free_sockets = PlayerItem { sockets: [1, 2, 0, 5, 0, 0], ..PlayerItem::default() };
    assert_eq!(carried_sockets(&free_sockets, tables.item(SWORD_0).unwrap(), [0; 6]), [1, 1, 0, 0, 0, 0], "a better free socket becomes an ordinary one; counting stops at the first empty socket");
    let mut necklace = tables.item(SWORD_0).unwrap().clone();
    necklace.kind = ITEM_ARMOR as u8;
    necklace.sub_type = ARMOR_NECK as u8;
    let accessory = PlayerItem { sockets: [3, 9, 0, 0, 7, 0], ..PlayerItem::default() };
    assert_eq!(carried_sockets(&accessory, &necklace, [1; 6]), accessory.sockets, "an accessory keeps all of them");
}

#[test]
fn the_offer_names_the_recipe_and_remembers_the_item() {
    let tables = tables_with(90);
    let character = player_with_sword(10_000);
    let (packet, window) = offer(&character, 0, REFINE_TYPE_NORMAL as u8, None, &tables).unwrap();
    let information = RefineInformation::decode(&mut &packet[..]).unwrap();
    assert_eq!((information.header, information.kind, information.pos), (game_to_client::REFINE_INFORMATION, REFINE_TYPE_NORMAL as u8, 0));
    assert_eq!((information.src_vnum, information.result_vnum, information.cost, information.prob), (SWORD_0, SWORD_1, 600, 90));
    assert_eq!((information.material_count, information.materials[0].vnum, information.materials[0].count), (1, MATERIAL, 2));
    assert_eq!(window, RefineWindow { cell: 0, item_id: 1, kind: REFINE_TYPE_NORMAL as u8, scroll: None });
}

#[test]
fn some_items_get_no_offer() {
    let tables = tables_with(90);
    let mut character = player_with_sword(10_000);
    character.inventory.put(carried(3, 2, SWORD_2, 1));
    assert_eq!(offer(&character, 2, REFINE_TYPE_NORMAL as u8, None, &tables).unwrap_err(), Some(CANNOT_IMPROVE_LINE), "the last grade");
    assert_eq!(offer(&character, 9, REFINE_TYPE_NORMAL as u8, None, &tables).unwrap_err(), None, "an empty cell");
    assert_eq!(offer(&character, 0, REFINE_TYPE_MONEY_ONLY as u8, None, &tables).unwrap_err(), Some(DEMON_TOWER_ONCE_LINE), "the demon tower is done");
}

#[test]
fn a_free_refine_costs_nothing_and_is_for_low_weapons_only() {
    let tables = tables_with(90);
    let mut character = player_with_sword(10_000);
    character.quests.set_flag(FREE_REFINE_FLAG, 1);
    let (packet, _) = offer(&character, 0, REFINE_TYPE_NORMAL as u8, None, &tables).unwrap();
    assert_eq!(RefineInformation::decode(&mut &packet[..]).unwrap().cost, 0);
    let mut high = tables.copied();
    high.items.get_mut(&SWORD_0).unwrap().limits[0] = ItemLimit { kind: LIMIT_LEVEL as u8, value: 30 };
    assert_eq!(offer(&character, 0, REFINE_TYPE_NORMAL as u8, None, &high).unwrap_err(), Some(FREE_REFINE_WEAPONS_LINE));
}

impl BootTables {
    /// The item and refine tables of a test (the tables are not `Clone`).
    fn copied(&self) -> BootTables {
        BootTables { items: self.items.clone(), refines: self.refines.clone(), refined_from: self.refined_from.clone(), item_apply_random: std::sync::Arc::clone(&self.item_apply_random), ..BootTables::default() }
    }
}

#[test]
fn a_blacksmith_success_puts_the_next_grade_in_place_and_takes_gold_and_materials() {
    let tables = tables_with(100);
    let mut character = player_with_sword(10_000);
    let window = blacksmith_window(&character, &tables);
    let outcome = answer(&mut character, &window, &request(0, REFINE_TYPE_NORMAL), &item_ids(), &tables, &mut fastrand::Rng::with_seed(1));
    let refined = character.inventory.get((WINDOW_INVENTORY, 0)).unwrap();
    assert_eq!((refined.vnum, refined.id, refined.count), (SWORD_1, 1000, 1));
    assert_eq!(refined.sockets, [28030, 28031, 1, 0, 0, 0], "stones carried over, the broken piece dropped");
    assert_eq!(refined.attr[0], PlayerItemAttribute { kind: 1, value: 500 });
    assert_eq!(character.gold(), 9_400);
    assert_eq!(character.inventory.count_of(MATERIAL), 0);
    assert!(outcome.change.destroys.contains(&1) && outcome.change.destroys.contains(&2), "the old item and the materials are gone");
    assert!(outcome.change.saves.iter().any(|item| item.id == 1000));
    assert!(has_chat(&outcome.change, "RefineSuceeded"));
    assert!(has_close(&outcome.change), "no automatic next refine was asked for");
    assert_eq!(outcome.reopened, None);
}

#[test]
fn a_blacksmith_failure_destroys_the_item_and_still_costs() {
    let tables = tables_with(0);
    let mut character = player_with_sword(10_000);
    let window = blacksmith_window(&character, &tables);
    let outcome = answer(&mut character, &window, &request(0, REFINE_TYPE_NORMAL), &item_ids(), &tables, &mut fastrand::Rng::with_seed(1));
    assert!(character.inventory.get((WINDOW_INVENTORY, 0)).is_none());
    assert_eq!(character.gold(), 9_400);
    assert!(has_chat(&outcome.change, "RefineFailed"));
    assert!(has_close(&outcome.change));
}

#[test]
fn asking_for_the_next_grade_opens_the_window_again() {
    let tables = tables_with(100);
    let mut character = player_with_sword(10_000);
    let window = blacksmith_window(&character, &tables);
    let outcome = answer(&mut character, &window, &RefineRequest { reopen: true, ..request(0, REFINE_TYPE_NORMAL) }, &item_ids(), &tables, &mut fastrand::Rng::with_seed(1));
    assert_eq!(outcome.reopened, Some(RefineWindow { cell: 0, item_id: 1000, kind: REFINE_TYPE_NORMAL as u8, scroll: None }));
    assert!(!has_close(&outcome.change));
    assert_eq!(character.quests.flag(AUTO_REFINE_FLAG), 1, "the choice is kept in a quest flag, as in the original");
}

#[test]
fn a_refused_refine_takes_nothing() {
    let tables = tables_with(100);
    let mut poor = player_with_sword(100);
    let window = blacksmith_window(&poor, &tables);
    let outcome = answer(&mut poor, &window, &request(0, REFINE_TYPE_NORMAL), &item_ids(), &tables, &mut fastrand::Rng::with_seed(1));
    assert_eq!(outcome.change.info_line, Some(NOT_ENOUGH_GOLD_LINE));
    assert_eq!((poor.gold(), poor.inventory.count_of(MATERIAL), poor.inventory.get((WINDOW_INVENTORY, 0)).map(|item| item.vnum)), (100, 2, Some(SWORD_0)));

    let mut without_materials = player_with_sword(10_000);
    without_materials.inventory.take((WINDOW_INVENTORY, 1));
    let outcome = answer(&mut without_materials, &window, &request(0, REFINE_TYPE_NORMAL), &item_ids(), &tables, &mut fastrand::Rng::with_seed(1));
    assert_eq!(outcome.change.info_line, Some(NOT_ENOUGH_MATERIALS_LINE));
    assert_eq!(without_materials.gold(), 10_000);
}

#[test]
fn an_answer_that_does_not_match_the_offer_does_nothing() {
    let tables = tables_with(100);
    let mut character = player_with_sword(10_000);
    character.inventory.put(carried(3, 2, SWORD_1, 1));
    let window = blacksmith_window(&character, &tables);
    for wrong in [request(2, REFINE_TYPE_NORMAL), request(0, REFINE_TYPE_MONEY_ONLY), request(0, REFINE_TYPE_SCROLL)] {
        let outcome = answer(&mut character, &window, &wrong, &item_ids(), &tables, &mut fastrand::Rng::with_seed(1));
        assert!(outcome.change.packets.is_empty() && outcome.change.info_line.is_none(), "{wrong:?}");
    }
    // Another item moved into the offered cell is not the offered item.
    let swapped = RefineWindow { item_id: 99, ..window };
    let outcome = answer(&mut character, &swapped, &request(0, REFINE_TYPE_NORMAL), &item_ids(), &tables, &mut fastrand::Rng::with_seed(1));
    assert!(outcome.change.packets.is_empty());
    assert_eq!(character.gold(), 10_000);
}

#[test]
fn chosen_potions_must_be_there_and_are_used_up() {
    let tables = tables_with(0);
    let mut character = player_with_sword(10_000);
    let window = blacksmith_window(&character, &tables);
    let with_potion = RefineRequest { potions: [true, false, false], potion_total: 5, ..request(0, REFINE_TYPE_NORMAL) };
    let outcome = answer(&mut character, &window, &with_potion, &item_ids(), &tables, &mut fastrand::Rng::with_seed(1));
    assert_eq!(outcome.change.info_line, Some(POTION_MISSING_LINE));
    let outcome = answer(&mut character, &window, &RefineRequest { potion_total: 101, ..with_potion.clone() }, &item_ids(), &tables, &mut fastrand::Rng::with_seed(1));
    assert_eq!(outcome.change.info_line, Some(POTION_OVERFLOW_LINE));

    character.inventory.put(carried(4, 3, LOW_POTION, 3));
    answer(&mut character, &window, &with_potion, &item_ids(), &tables, &mut fastrand::Rng::with_seed(1));
    assert_eq!(character.inventory.count_of(LOW_POTION), 2, "one potion per attempt");
}

#[test]
fn a_potion_adds_its_points_to_the_chance() {
    // Recipe 1 at 0 never works; a low potion (5 points) makes the rolls 1 to 5 work.
    let tables = tables_with(0);
    let successes = (0..200)
        .filter(|seed| {
            let mut character = player_with_sword(10_000);
            character.inventory.put(carried(4, 3, LOW_POTION, 1));
            let window = blacksmith_window(&character, &tables);
            let with_potion = RefineRequest { potions: [true, false, false], potion_total: 5, ..request(0, REFINE_TYPE_NORMAL) };
            answer(&mut character, &window, &with_potion, &item_ids(), &tables, &mut fastrand::Rng::with_seed(*seed));
            character.inventory.get((WINDOW_INVENTORY, 0)).is_some()
        })
        .count();
    assert!(successes > 0 && successes < 40, "about one in twenty: {successes}");
}

#[test]
fn the_demon_tower_refines_for_gold_only_while_it_grants_refines() {
    let tables = tables_with(100);
    let mut character = player_with_sword(10_000);
    character.quests.set_flag(DEMON_TOWER_FLAG, 2);
    let (packet, window) = offer(&character, 0, REFINE_TYPE_MONEY_ONLY as u8, None, &tables).unwrap();
    assert_eq!(RefineInformation::decode(&mut &packet[..]).unwrap().material_count, 0, "no materials are asked for");
    answer(&mut character, &window, &request(0, REFINE_TYPE_MONEY_ONLY), &item_ids(), &tables, &mut fastrand::Rng::with_seed(1));
    assert_eq!(character.inventory.get((WINDOW_INVENTORY, 0)).map(|item| item.vnum), Some(SWORD_1));
    assert_eq!(character.inventory.count_of(MATERIAL), 2, "the materials stay");
    assert_eq!(character.quests.flag(DEMON_TOWER_FLAG), 1);
}

fn scroll_window(character: &PlayerCharacter, scroll_vnum: u32, tables: &BootTables) -> RefineWindow {
    let kind = scroll_answer(tables.item(scroll_vnum).unwrap(), tables.item(character.inventory.get((WINDOW_INVENTORY, 0)).unwrap().vnum).unwrap()).unwrap();
    offer(character, 0, kind, Some(5), tables).unwrap().1
}

#[test]
fn a_blessing_scroll_failure_sends_the_item_one_grade_back() {
    let tables = tables_with(100);
    let mut character = player(10_000);
    character.inventory.put(carried(1, 0, SWORD_1, 1));
    character.inventory.put(carried(6, 5, BLESSING_SCROLL, 2));
    // Recipe 2 always works; make it fail with a recipe of 0.
    let mut failing = tables.copied();
    failing.refines.insert(2, recipe(2, 1200, 0, &[]));
    let window = scroll_window(&character, BLESSING_SCROLL, &failing);
    let outcome = answer(&mut character, &window, &request(0, REFINE_TYPE_SCROLL), &item_ids(), &failing, &mut fastrand::Rng::with_seed(1));
    assert_eq!(character.inventory.get((WINDOW_INVENTORY, 0)).map(|item| item.vnum), Some(SWORD_0));
    assert_eq!(character.inventory.count_of(BLESSING_SCROLL), 1, "the scroll is used up");
    assert_eq!(character.gold(), 8_800);
    assert!(has_chat(&outcome.change, "RefineFailed"));
}

#[test]
fn a_magic_metal_failure_leaves_the_item_as_it_was() {
    let mut tables = tables_with(100);
    tables.refines.insert(2, recipe(2, 1200, 0, &[]));
    let mut character = player(10_000);
    character.inventory.put(carried(1, 0, SWORD_1, 1));
    character.inventory.put(carried(6, 5, MAGIC_METAL, 1));
    let window = scroll_window(&character, MAGIC_METAL, &tables);
    assert_eq!(window.kind, REFINE_TYPE_HYUNIRON as u8);
    answer(&mut character, &window, &request(0, REFINE_TYPE_HYUNIRON), &item_ids(), &tables, &mut fastrand::Rng::with_seed(1));
    assert_eq!(character.inventory.get((WINDOW_INVENTORY, 0)).map(|item| (item.vnum, item.id)), Some((SWORD_1, 1)));
    assert_eq!(character.inventory.count_of(MAGIC_METAL), 0);
}

#[test]
fn a_scroll_success_reopens_the_window_while_scrolls_are_left() {
    let tables = tables_with(100);
    let mut character = player_with_sword(10_000);
    character.inventory.put(carried(6, 5, WAR_GOD_SCROLL, 2));
    let window = scroll_window(&character, WAR_GOD_SCROLL, &tables);
    let reopen = RefineRequest { reopen: true, ..request(0, REFINE_TYPE_MUSIN) };
    let outcome = answer(&mut character, &window, &reopen, &item_ids(), &tables, &mut fastrand::Rng::with_seed(1));
    assert_eq!(character.inventory.get((WINDOW_INVENTORY, 0)).map(|item| item.vnum), Some(SWORD_1));
    assert_eq!(outcome.reopened.map(|window| (window.kind, window.scroll)), Some((REFINE_TYPE_SCROLL as u8, Some((5, 6)))), "it comes back as an ordinary scroll refine");
}

#[test]
fn scrolls_refuse_grades_they_are_not_for() {
    let tables = tables_with(100);
    let mut character = player(10_000);
    character.inventory.put(carried(1, 0, SWORD_2, 1));
    let mut sword_4 = tables.copied();
    sword_4.items.insert(SWORD_2, item(SWORD_2, "Sword+4", ITEM_WEAPON, 13, 2));
    sword_4.items.insert(13, item(13, "Sword+5", ITEM_WEAPON, 0, 0));
    character.inventory.put(carried(6, 5, WAR_GOD_SCROLL, 1));
    let window = offer(&character, 0, REFINE_TYPE_MUSIN as u8, Some(5), &sword_4).unwrap().1;
    let outcome = answer(&mut character, &window, &request(0, REFINE_TYPE_MUSIN), &item_ids(), &sword_4, &mut fastrand::Rng::with_seed(1));
    assert_eq!(outcome.change.info_line, Some(WAR_GOD_GRADE_LINE));
    assert_eq!(character.inventory.count_of(WAR_GOD_SCROLL), 1, "a refused scroll stays");

    character.inventory.take((WINDOW_INVENTORY, 5));
    character.inventory.put(carried(7, 5, MEMO_SCROLL, 1));
    let window = offer(&character, 0, REFINE_TYPE_SCROLL as u8, Some(5), &sword_4).unwrap().1;
    let outcome = answer(&mut character, &window, &request(0, REFINE_TYPE_SCROLL), &item_ids(), &sword_4, &mut fastrand::Rng::with_seed(1));
    assert_eq!(outcome.change.info_line, Some(MEMO_GRADE_LINE), "this memo is for +1 items");
}

#[test]
fn one_stone_of_a_stack_is_refined_into_a_free_place() {
    let tables = tables_with(100);
    let mut character = player(10_000);
    character.inventory.put(carried(1, 0, STONE_3, 3));
    character.inventory.put(carried(6, 5, BLESSING_SCROLL, 1));
    let window = scroll_window(&character, BLESSING_SCROLL, &tables);
    let outcome = answer(&mut character, &window, &request(0, REFINE_TYPE_SCROLL), &item_ids(), &tables, &mut fastrand::Rng::with_seed(1));
    assert_eq!(character.inventory.count_of(STONE_3), 2, "the stack shrinks by one");
    assert_eq!(character.inventory.count_of(STONE_4), 1);
    assert!(has_close(&outcome.change), "no scroll left");
}

#[test]
fn a_scroll_put_on_an_item_offers_its_refine() {
    let tables = tables_with(100);
    let mut character = player_with_sword(10_000);
    character.inventory.put(carried(6, 5, BLESSING_SCROLL, 1));
    let place = |cell: u16| ItemPos { window_type: WINDOW_INVENTORY, cell };
    let (_, window) = scroll_offer(&character, &place(5), &place(0), &tables).unwrap().unwrap();
    assert_eq!(window, RefineWindow { cell: 0, item_id: 1, kind: REFINE_TYPE_SCROLL as u8, scroll: Some((5, 6)) });
    assert!(scroll_offer(&character, &place(1), &place(0), &tables).is_none(), "a material is no scroll");
    assert_eq!(scroll_offer(&character, &place(5), &place(9), &tables), Some(Err(None)), "nothing to put it on");
}

/// `docs/plans/apply-random.md`, rule 2: the refined item keeps the rolled type and path of the old one and takes the
/// value of its own grade; a failed blessing scroll does the same one grade down. The roll is in the new item itself.
#[test]
fn the_rolled_bonuses_go_over_to_the_next_grade_with_its_value() {
    use crate::item_apply_random::{ItemApplyRandomTable, RandomApply};
    use hyunasf_protocol::apply_types::{APPLY_ATTBONUS_STONE, APPLY_RANDOM};
    use hyunasf_protocol::generated::tables::ItemApply;
    let mut tables = tables_with(100);
    for vnum in [SWORD_0, SWORD_1, SWORD_2] {
        tables.items.get_mut(&vnum).unwrap().applies[1] = ItemApply { kind: APPLY_RANDOM as u8, value: 20 };
    }
    let path = |first: i32| (first..first + 16).map(|value| value.to_string()).collect::<Vec<_>>().join("\t");
    let random_table = format!("20\tAPPLY_ATTBONUS_STONE\t1\t{}\n20\tAPPLY_ATTBONUS_STONE\t2\t{}", path(10), path(100));
    tables.item_apply_random = std::sync::Arc::new(ItemApplyRandomTable::parse(&random_table).unwrap());
    let stone = APPLY_ATTBONUS_STONE as u8;
    let rolled_at = |value: i16| [RandomApply::default(), RandomApply { kind: stone, value, path: 2 }, RandomApply::default()];

    let mut character = player_with_sword(10_000);
    let mut sword = character.inventory.take((WINDOW_INVENTORY, 0)).unwrap();
    item_apply_random::set_rolled(&mut sword, &rolled_at(100));
    character.inventory.put(sword);
    let window = blacksmith_window(&character, &tables);
    answer(&mut character, &window, &request(0, REFINE_TYPE_NORMAL), &item_ids(), &tables, &mut fastrand::Rng::with_seed(1));
    let refined = character.inventory.get((WINDOW_INVENTORY, 0)).unwrap().clone();
    assert_eq!(refined.vnum, SWORD_1);
    assert_eq!(item_apply_random::rolled(&refined), rolled_at(101), "path 2 at +1");
    assert!(character.inventory.get((WINDOW_INVENTORY, 0)).is_some_and(|item| item.id != 1), "the old item is gone");

    // A failed blessing scroll: +1 back to +0, same path, the +0 value.
    character.inventory.put(carried(6, 5, BLESSING_SCROLL, 1));
    let mut failing = tables.copied();
    failing.refines.insert(2, recipe(2, 1200, 0, &[]));
    let window = scroll_window(&character, BLESSING_SCROLL, &failing);
    answer(&mut character, &window, &request(0, REFINE_TYPE_SCROLL), &item_ids(), &failing, &mut fastrand::Rng::with_seed(1));
    let back = character.inventory.get((WINDOW_INVENTORY, 0)).unwrap();
    assert_eq!(back.vnum, SWORD_0);
    assert_eq!(item_apply_random::rolled(back), rolled_at(100));
}
