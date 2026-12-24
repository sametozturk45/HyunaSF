//! Unit tests of `src/game/src/dragon_soul_actions.rs`; compiled into that module as its `tests` child.

use hyunasf_protocol::generated::constants::{ITEM_DS, ITEM_USE, LIMIT_TIMER_BASED_ON_WEAR, USE_TIME_CHARGE_PER};
use hyunasf_protocol::generated::tables::{ItemIDRangeTable, ItemLimit, ItemTable, PlayerTable};

use super::*;
use crate::dragon_soul_table::DragonSoulTable;

const DAY: i32 = 86_400;
/// A stone of the white type (intelligence) and one of the second type; an extractor of each kind and a charger.
const WHITE: u32 = 114_000;
const RED: u32 = 120_000;
const EXTRACTOR: u32 = 100_100;
const HEART_EXTRACTOR: u32 = 100_200;
const CHARGER: u32 = 100_001;
const FIRST_DECK_WHITE: Slot = (WINDOW_EQUIPMENT, 32);
const SECOND_DECK_WHITE: Slot = (WINDOW_EQUIPMENT, 38);
/// The first cell of the box of the white stones of that class.
const WHITE_BOX: Slot = (WINDOW_DRAGON_SOUL, 128);

fn tables() -> BootTables {
    let stone = |vnum, sub_type| {
        let mut proto = ItemTable { vnum, kind: ITEM_DS as u8, sub_type, size: 1, ..ItemTable::default() };
        proto.limits[0] = ItemLimit { kind: LIMIT_TIMER_BASED_ON_WEAR as u8, value: DAY };
        proto
    };
    let tool = |vnum, kind: u32, sub_type: u32| ItemTable { vnum, kind: kind as u8, sub_type: sub_type as u8, size: 1, ..ItemTable::default() };
    let mut charger = tool(CHARGER, ITEM_USE, USE_TIME_CHARGE_PER);
    charger.values[0] = 50;
    let items = [stone(WHITE, 0), stone(RED, 1), tool(EXTRACTOR, ITEM_EXTRACT, EXTRACT_DRAGON_SOUL), tool(HEART_EXTRACTOR, ITEM_EXTRACT, EXTRACT_DRAGON_HEART), charger, tool(dragon_soul::DRAGON_HEART_VNUM, ITEM_USE, USE_TIME_CHARGE_PER), tool(DRAGON_SOUL_CHANGE_SCROLL_VNUM, ITEM_USE, 0)];
    let file = std::fs::read(concat!(env!("CARGO_MANIFEST_DIR"), "/../../data/server/locale/dragon_soul_table.txt")).unwrap();
    BootTables { items: items.into_iter().map(|item| (item.vnum, item)).collect(), dragon_soul: DragonSoulTable::parse(&file).unwrap().into(), ..BootTables::default() }
}

fn player() -> PlayerCharacter {
    PlayerCharacter::new(1, PlayerTable { id: 7, level: 60, iq: 3, gold: 1_000_000, ..PlayerTable::default() }, 1)
}

fn item_ids() -> ItemIdAllocator {
    let ids = ItemIdAllocator::default();
    ids.set_range(&ItemIDRangeTable { min: 1000, max: 1999, usable_item_id_min: 1000 });
    ids
}

/// Gives an item the way everything arrives, and says where it lies.
fn give(character: &mut PlayerCharacter, vnum: u32, tables: &BootTables, ids: &ItemIdAllocator) -> Slot {
    let change = character.auto_give_item(vnum, 1, ids, Some(tables));
    let item = change.saves.last().expect("there is room");
    (item.window, item.pos)
}

fn seconds_left(character: &PlayerCharacter, slot: Slot) -> i32 {
    character.inventory.get(slot).unwrap().sockets[SOCKET_REMAINING_SECONDS]
}

fn works(character: &PlayerCharacter, slot: Slot) -> bool {
    dragon_soul::is_active(character.inventory.get(slot).unwrap())
}

fn intelligence(character: &PlayerCharacter) -> i32 {
    character.points_packet().points[crate::point_types::POINT_IQ] as i32
}

#[test]
fn a_new_stone_goes_into_its_box_and_only_there_or_into_its_deck_cell() {
    let (tables, ids, mut character) = (tables(), item_ids(), player());
    assert_eq!(give(&mut character, WHITE, &tables, &ids), WHITE_BOX);
    assert!(character.move_stone(WHITE_BOX, (WINDOW_DRAGON_SOUL, 0), &tables).packets.is_empty(), "the box of another class");
    assert!(character.move_stone(WHITE_BOX, (WINDOW_EQUIPMENT, 33), &tables).packets.is_empty(), "the cell of another type");
    assert!(!character.move_stone(WHITE_BOX, (WINDOW_DRAGON_SOUL, 140), &tables).packets.is_empty());
    assert!(!character.move_stone((WINDOW_DRAGON_SOUL, 140), FIRST_DECK_WHITE, &tables).packets.is_empty());
    give(&mut character, WHITE, &tables, &ids);
    assert_eq!(character.move_stone(WHITE_BOX, FIRST_DECK_WHITE, &tables).info_line, Some(dragon_soul::DECK_CELL_TAKEN_LINE));
    // Taken out over a place it cannot lie on, it finds one by itself.
    let change = character.move_stone(FIRST_DECK_WHITE, (WINDOW_INVENTORY, 1), &tables);
    assert_eq!(change.info_line, Some(dragon_soul::TAKEN_OUT_LINE));
    assert!(character.inventory.get((WINDOW_DRAGON_SOUL, 129)).is_some());
}

#[test]
fn the_stones_of_the_running_deck_and_no_others_give_their_bonuses() {
    let (tables, ids, mut character) = (tables(), item_ids(), player());
    let before = intelligence(&character);
    for deck_cell in [FIRST_DECK_WHITE, SECOND_DECK_WHITE] {
        let slot = give(&mut character, WHITE, &tables, &ids);
        character.move_stone(slot, deck_cell, &tables);
    }
    assert_eq!(intelligence(&character), before, "worn, but no deck runs");
    character.activate_deck(0, &tables);
    let bonus = i32::from(character.inventory.get(FIRST_DECK_WHITE).unwrap().attr[0].value);
    assert!(bonus > 0);
    assert_eq!(intelligence(&character), before + bonus);
    assert_eq!((character.active_deck(), works(&character, FIRST_DECK_WHITE), works(&character, SECOND_DECK_WHITE)), (Some(0), true, false));
    assert!(character.activate_deck(0, &tables).packets.is_empty(), "it runs already");
    character.activate_deck(1, &tables);
    assert_eq!((character.active_deck(), works(&character, FIRST_DECK_WHITE), works(&character, SECOND_DECK_WHITE)), (Some(1), false, true));
    assert!(character.activate_deck(2, &tables).packets.is_empty(), "there is no third deck");
    character.deactivate_decks(&tables);
    assert_eq!((character.active_deck(), intelligence(&character)), (None, before));
}

#[test]
fn a_working_stone_is_written_down_every_minute_and_stops_when_its_time_is_up() {
    let (tables, ids, mut character) = (tables(), item_ids(), player());
    let slot = give(&mut character, WHITE, &tables, &ids);
    character.move_stone(slot, FIRST_DECK_WHITE, &tables);
    assert!((0..100).all(|_| character.stone_tick(&tables).saves.is_empty()), "no deck runs");
    character.activate_deck(0, &tables);
    assert!((0..59).all(|_| character.stone_tick(&tables).saves.is_empty()));
    assert_eq!(character.stone_tick(&tables).saves.len(), 1);
    assert_eq!(seconds_left(&character, FIRST_DECK_WHITE), DAY - 60);
    let mut stone = character.inventory.take(FIRST_DECK_WHITE).unwrap();
    stone.sockets[SOCKET_REMAINING_SECONDS] = 5;
    character.inventory.put(stone);
    assert!((0..4).all(|_| character.stone_tick(&tables).saves.is_empty()));
    character.stone_tick(&tables);
    assert_eq!((seconds_left(&character, FIRST_DECK_WHITE), works(&character, FIRST_DECK_WHITE), character.active_deck()), (0, false, None));
}

#[test]
fn taking_the_last_working_stone_out_stops_the_deck_and_a_stone_put_in_works_at_once() {
    let (tables, ids, mut character) = (tables(), item_ids(), player());
    let slot = give(&mut character, WHITE, &tables, &ids);
    character.move_stone(slot, FIRST_DECK_WHITE, &tables);
    character.activate_deck(0, &tables);
    let red = give(&mut character, RED, &tables, &ids);
    character.move_stone(red, (WINDOW_EQUIPMENT, 33), &tables);
    assert!(works(&character, (WINDOW_EQUIPMENT, 33)));
    character.move_stone(FIRST_DECK_WHITE, WHITE_BOX, &tables);
    assert_eq!((character.active_deck(), works(&character, WHITE_BOX)), (Some(0), false));
    character.move_stone((WINDOW_EQUIPMENT, 33), red, &tables);
    assert_eq!(character.active_deck(), None);
}

#[test]
fn the_stored_deck_runs_again_after_login() {
    let (tables, ids, mut character) = (tables(), item_ids(), player());
    let slot = give(&mut character, WHITE, &tables, &ids);
    character.move_stone(slot, FIRST_DECK_WHITE, &tables);
    character.activate_deck(0, &tables);
    let mut items = character.inventory.take_all();
    items.iter_mut().for_each(|item| item.owner = 7);
    let mut again = player();
    again.inventory.load(items, Some(&tables));
    again.equipment_loaded(Some(&tables));
    assert!(!works(&again, FIRST_DECK_WHITE), "nothing works before the effects are there");
    let stored = [AffectElement { kind: DECK_AFFECTS[0], ..AffectElement::default() }, AffectElement { kind: dragon_soul::AFFECT_QUALIFIED, ..AffectElement::default() }];
    again.resume_alchemy(&stored, &tables);
    assert!(works(&again, FIRST_DECK_WHITE));
    assert!(again.has_affect(dragon_soul::AFFECT_QUALIFIED) && again.has_affect(DECK_AFFECTS[0]) && !again.has_affect(DECK_AFFECTS[1]));
    assert!(again.remove_affects_by_client_key(DECK_AFFECTS[0]).is_empty(), "a click on the effect does not end it");
}

#[test]
fn an_extractor_takes_a_worn_stone_out_and_is_used_up() {
    let (tables, ids, mut character, mut random) = (tables(), item_ids(), player(), fastrand::Rng::with_seed(1));
    let slot = give(&mut character, WHITE, &tables, &ids);
    let extractor = give(&mut character, EXTRACTOR, &tables, &ids);
    let unused = character.use_alchemy_item(extractor, slot, &tables, &ids, &mut random).unwrap();
    assert!(unused.packets.is_empty(), "the stone is not worn");
    character.move_stone(slot, FIRST_DECK_WHITE, &tables);
    let change = character.use_alchemy_item(extractor, FIRST_DECK_WHITE, &tables, &ids, &mut random).unwrap();
    assert_eq!((change.info_line, change.destroys.len()), (Some(dragon_soul::TAKEN_OUT_LINE), 1));
    assert!(character.inventory.get(WHITE_BOX).is_some() && character.inventory.get(extractor).is_none());
}

#[test]
fn a_drained_stone_is_gone_and_leaves_a_charged_heart_with_luck() {
    let (tables, mut random, mut outcomes) = (tables(), fastrand::Rng::with_seed(1), std::collections::BTreeSet::new());
    for _ in 0..60 {
        let (ids, mut character) = (item_ids(), player());
        let slot = give(&mut character, WHITE, &tables, &ids);
        let extractor = give(&mut character, HEART_EXTRACTOR, &tables, &ids);
        let change = character.use_alchemy_item(extractor, slot, &tables, &ids, &mut random).unwrap();
        assert!(character.inventory.get(slot).is_none());
        assert_eq!(change.destroys.len(), 2);
        let heart = change.saves.iter().find(|item| item.vnum == dragon_soul::DRAGON_HEART_VNUM);
        assert_eq!(heart.is_some(), change.info_line == Some(dragon_soul::DRAINED_LINE));
        assert!(heart.is_none_or(|heart| [5, 15, 30, 50].contains(&heart.sockets[SOCKET_CHARGE])));
        outcomes.insert(heart.is_some());
    }
    assert_eq!(outcomes.len(), 2, "both happen");
}

#[test]
fn a_charger_fills_an_empty_stone_and_is_not_wasted_on_a_full_one() {
    let (tables, ids, mut character, mut random) = (tables(), item_ids(), player(), fastrand::Rng::with_seed(1));
    let slot = give(&mut character, WHITE, &tables, &ids);
    let charger = give(&mut character, CHARGER, &tables, &ids);
    assert_eq!(character.use_alchemy_item(charger, slot, &tables, &ids, &mut random).unwrap().info_line, Some(dragon_soul::NOT_CHARGED_LINE));
    let mut stone = character.inventory.take(slot).unwrap();
    stone.sockets[SOCKET_REMAINING_SECONDS] = 0;
    character.inventory.put(stone);
    character.use_alchemy_item(charger, slot, &tables, &ids, &mut random).unwrap();
    assert_eq!(seconds_left(&character, slot), DAY / 2);
    assert!(character.inventory.get(charger).is_none());
}

#[test]
fn the_change_scroll_works_on_a_lying_stone_only() {
    let (tables, ids, mut character, mut random) = (tables(), item_ids(), player(), fastrand::Rng::with_seed(1));
    let slot = give(&mut character, WHITE, &tables, &ids);
    let scroll = give(&mut character, DRAGON_SOUL_CHANGE_SCROLL_VNUM, &tables, &ids);
    character.move_stone(slot, FIRST_DECK_WHITE, &tables);
    assert_eq!(character.use_alchemy_item(scroll, FIRST_DECK_WHITE, &tables, &ids, &mut random).unwrap().info_line, Some(dragon_soul::TAKE_IT_OFF_FIRST_LINE));
    character.move_stone(FIRST_DECK_WHITE, slot, &tables);
    assert_eq!(character.use_alchemy_item(scroll, slot, &tables, &ids, &mut random).unwrap().info_line, Some(dragon_soul::CHANGED_LINE));
    assert!(character.inventory.get(scroll).is_none());
    assert!(character.use_alchemy_item(slot, slot, &tables, &ids, &mut random).is_none(), "a stone is no tool");
}

#[test]
fn a_refine_takes_the_stones_and_the_gold_and_answers_last() {
    let (mut tables, ids, mut character, mut random) = (tables(), item_ids(), player(), fastrand::Rng::with_seed(1));
    let better = tables.items[&WHITE].clone();
    tables.items.insert(WHITE + 1000, ItemTable { vnum: WHITE + 1000, ..better });
    let slots = [give(&mut character, WHITE, &tables, &ids), give(&mut character, WHITE, &tables, &ids)];
    let change = character.refine_stones(RefineKind::Grade, &slots, &tables, &ids, &mut random);
    assert_eq!((change.destroys.len(), character.gold()), (2, 1_000_000 - 150_000));
    let made = change.saves.last().unwrap();
    let is_better = made.vnum == WHITE + 1000;
    let answer = if is_better { DS_SUB_HEADER_REFINE_SUCCEED } else { DS_SUB_HEADER_REFINE_FAIL };
    assert_eq!(change.packets.last(), Some(&dragon_soul::window_packet(answer, Some((made.window, made.pos)))));
    assert_eq!(made.sockets[SOCKET_REMAINING_SECONDS], DAY);
    assert_eq!(character.stone_list(Some(&tables)).len(), 1);

    // A refused refine takes nothing.
    let refused = character.refine_stones(RefineKind::Grade, &[(made.window, made.pos)], &tables, &ids, &mut random);
    assert_eq!((refused.saves.len(), refused.destroys.len(), refused.packets.len(), character.gold()), (0, 0, 1, 850_000));
}

#[test]
fn a_stone_moves_the_health_when_its_deck_starts_but_not_again_at_every_login() {
    use hyunasf_protocol::generated::constants::APPLY_MAX_HP_PCT;
    use hyunasf_protocol::generated::tables::PlayerItemAttribute;
    let (tables, ids) = (tables(), item_ids());
    let mut table = player().table().clone();
    table.random_hp = 9_000;
    let mut character = PlayerCharacter::new(1, table, 1);
    let bare = character.max_hit_points();
    give(&mut character, WHITE, &tables, &ids);
    character.move_stone(WHITE_BOX, FIRST_DECK_WHITE, &tables);
    let mut stone = character.inventory.take(FIRST_DECK_WHITE).unwrap();
    stone.attr = Default::default();
    stone.attr[0] = PlayerItemAttribute { kind: APPLY_MAX_HP_PCT as u8, value: 10 };
    character.inventory.put(stone);

    character.vitals.take_damage(bare - 5_000);
    character.activate_deck(0, &tables);
    assert_eq!((character.vitals.snapshot().hit_points, character.max_hit_points()), (5_500, bare + bare / 10));

    // Saved wounded, and saved with more than the bare maximum: both come back as they were, login after login.
    for saved in [5_500, bare + 100] {
        let mut table = character.table().clone();
        table.hp = saved as i32;
        let mut again = PlayerCharacter::new(1, table, 1);
        again.inventory.load(vec![character.inventory.get(FIRST_DECK_WHITE).unwrap().clone()], Some(&tables));
        again.equipment_loaded(Some(&tables));
        let resumed = again.resume_alchemy(&[AffectElement { kind: DECK_AFFECTS[0], ..AffectElement::default() }], &tables);
        assert!(works(&again, FIRST_DECK_WHITE));
        assert_eq!(again.vitals.snapshot().hit_points, saved);
        assert!(resumed.packets.contains(&again.points_packet().to_wire_bytes()));
    }
}
