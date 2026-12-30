//! Unit tests of `src/game/src/player_character.rs`; compiled into that module as its `tests` child.

use super::*;

fn warrior() -> PlayerCharacter {
    let table = PlayerTable {
        name: FixedCString::from_text("Hero"),
        job: 0,
        level: 1,
        st: 6,
        ht: 4,
        dx: 3,
        iq: 3,
        hp: 760,
        sp: 260,
        gold: 50,
        stamina: 820,
        x: 459_800,
        y: 953_900,
        skill_group: 1,
        ..PlayerTable::default()
    };
    PlayerCharacter::new(7, table, 1)
}

#[test]
fn saving_stores_the_new_place_and_whole_minutes_of_play_time() {
    let mut character = warrior();
    character.move_to(460_000, 954_000, 9);
    character.set_map_index(1);
    character.play_time_checkpoint -= Duration::from_secs(150); // two and a half minutes ago
    let saved = character.save_table("192.0.2.7");
    assert_eq!((saved.x, saved.y, saved.dir, saved.map_index), (460_000, 954_000, 9, 1));
    assert_eq!((saved.playtime, saved.ip.to_text_lossy().as_str()), (2, "192.0.2.7"));
    // The half minute that is left counts towards the next save.
    character.play_time_checkpoint -= Duration::from_secs(40);
    assert_eq!(character.save_table("192.0.2.7").playtime, 3);
}

/// A warrior on the map 1 who was just sent into the private copy 3510000 of the map 351.
fn warrior_on_the_way_into_a_private_map() -> PlayerCharacter {
    let mut character = warrior();
    character.move_to(460_000, 954_000, 0);
    character.set_map_index(1);
    character.warp_to(MapPlace { map_index: 3_510_000, x: 700, y: 800 });
    character
}

#[test]
fn a_warp_into_a_private_map_stores_the_way_there_and_the_way_back() {
    let saved = warrior_on_the_way_into_a_private_map().save_table("");
    assert_eq!((saved.map_index, saved.x, saved.y), (3_510_000, 700, 800));
    assert_eq!((saved.exit_map_index, saved.exit_x, saved.exit_y), (1, 460_000, 954_000));
}

#[test]
fn whoever_leaves_the_game_in_a_private_map_wakes_up_where_it_came_from() {
    let stored = warrior_on_the_way_into_a_private_map().save_table("");
    let mut inside = PlayerCharacter::new(2, stored, 1);
    inside.move_to(900, 900, 0);
    let saved = inside.save_table("");
    assert_eq!((saved.map_index, saved.x, saved.y), (1, 460_000, 954_000));
    // The character itself is still inside.
    assert_eq!(inside.map_place(), MapPlace { map_index: 3_510_000, x: 900, y: 900 });
    // From one place of the private map to another the way back stays the same.
    inside.warp_to(MapPlace { map_index: 3_510_000, x: 100, y: 100 });
    let saved = inside.save_table("");
    assert_eq!((saved.map_index, saved.x, saved.exit_map_index, saved.exit_x), (3_510_000, 100, 1, 460_000));
}

#[test]
fn a_tall_armor_taken_off_lands_where_both_of_its_rows_fit() {
    use hyunasf_protocol::generated::constants::{ITEM_ARMOR, WEARABLE_BODY};
    use hyunasf_protocol::generated::tables::{ItemTable, PlayerItem};
    let armor = ItemTable { vnum: 100, kind: ITEM_ARMOR as u8, wear_flags: WEARABLE_BODY, size: 2, ..ItemTable::default() };
    let potion = ItemTable { vnum: 101, size: 1, ..ItemTable::default() };
    let tables = BootTables { items: [(100, armor), (101, potion)].into(), ..BootTables::default() };

    let mut character = warrior();
    character.inventory.load(
        vec![
            PlayerItem { id: 1, window: WINDOW_EQUIPMENT, pos: 0, vnum: 100, count: 1, ..PlayerItem::default() },
            // The potion sits under cell 0, so a tall item cannot start there.
            PlayerItem { id: 2, window: WINDOW_INVENTORY, pos: 5, vnum: 101, count: 1, ..PlayerItem::default() },
        ],
        Some(&tables),
    );
    let change = character.use_item(&ItemPos { window_type: WINDOW_INVENTORY, cell: 1080 }, Some(&tables), &ItemUseRegistry::standard());
    assert_eq!(change.saves.len(), 1);
    assert_eq!((change.saves[0].window, change.saves[0].pos), (WINDOW_INVENTORY, 1), "cells 1 and 6 are free");
}

#[test]
fn a_dragged_item_that_would_overlap_another_is_refused_unless_they_can_swap() {
    use hyunasf_protocol::generated::tables::{ItemTable, PlayerItem};
    let tall = ItemTable { vnum: 100, size: 2, ..ItemTable::default() };
    let small = ItemTable { vnum: 101, size: 1, ..ItemTable::default() };
    let tables = BootTables { items: [(100, tall), (101, small)].into(), ..BootTables::default() };
    let mut character = warrior();
    let carried = |id, pos, vnum| PlayerItem { id, window: WINDOW_INVENTORY, pos, vnum, count: 1, ..PlayerItem::default() };
    // The tall item stands on cells 0 and 5, the small one on 1.
    character.inventory.load(vec![carried(1, 0, 100), carried(2, 1, 101)], Some(&tables));
    let cell = |cell| ItemPos { window_type: WINDOW_INVENTORY, cell };

    // Onto the second row of itself: it only overlaps itself, so it simply moves down one row.
    let moved = character.move_item(&cell(0), &cell(5), 0, &ItemIdAllocator::default(), Some(&tables));
    assert_eq!(moved.saves[0].pos, 5);
    // A small item dragged onto the lower half of the tall one (now cells 5 and 10) is the swap case: the small
    // item takes the tall item's top cell only when the tall item fits where the small one was.
    let refused = character.move_item(&cell(1), &cell(10), 0, &ItemIdAllocator::default(), Some(&tables));
    assert!(refused.saves.is_empty() && refused.packets.is_empty(), "cell 10 is covered by the tall item, not its top");
    // Onto the top cell of the tall item: swap; the tall one lands on cell 1 (cells 1 and 6 are free).
    let swapped = character.move_item(&cell(1), &cell(5), 0, &ItemIdAllocator::default(), Some(&tables));
    assert_eq!(swapped.saves.len(), 2);
    let positions: Vec<(u32, u16)> = swapped.saves.iter().map(|item| (item.id, item.pos)).collect();
    assert!(positions.contains(&(1, 1)) && positions.contains(&(2, 5)), "{positions:?}");
}

#[test]
fn swapping_a_weapon_shows_the_bare_hands_before_the_new_weapon() {
    use hyunasf_protocol::generated::constants::{ITEM_WEAPON, WEAPON_BOW, WEAPON_DAGGER, WEARABLE_WEAPON};
    use hyunasf_protocol::generated::tables::{ItemTable, PlayerItem};
    let weapon = |vnum, sub_type| ItemTable { vnum, size: 1, kind: ITEM_WEAPON as u8, sub_type: sub_type as u8, wear_flags: WEARABLE_WEAPON, ..ItemTable::default() };
    let tables = BootTables { items: [(1009, weapon(1009, WEAPON_DAGGER)), (2009, weapon(2009, WEAPON_BOW))].into(), ..BootTables::default() };
    let mut character = warrior();
    let carried = |id, pos, vnum| PlayerItem { id, window: WINDOW_INVENTORY, pos, vnum, count: 1, ..PlayerItem::default() };
    character.inventory.load(vec![carried(1, 0, 1009), carried(2, 1, 2009)], Some(&tables));
    let carried_cell = |cell| ItemPos { window_type: WINDOW_INVENTORY, cell };
    let weapon_cell = inventory::client_cell((WINDOW_EQUIPMENT, u16::from(equipment::WEAR_WEAPON)));

    character.move_item(&carried_cell(0), &weapon_cell, 0, &ItemIdAllocator::default(), Some(&tables));
    assert_eq!(character.table.parts[1], 1009);
    // The bow replaces the dagger: the client first hears of hands without a weapon, then of the bow.
    let swap = character.move_item(&carried_cell(1), &weapon_cell, 0, &ItemIdAllocator::default(), Some(&tables));
    let weapon_parts: Vec<u32> = swap.packets.iter().filter(|packet| packet[0] == game_to_client::CHARACTER_UPDATE).map(|packet| CharacterUpdate::decode(&mut &packet[..]).unwrap().part[1]).collect();
    assert_eq!(weapon_parts, [0, 2009]);
    assert_eq!(swap.intermediate_looks.len(), 1, "the players in sight get the bare look too");
}

#[test]
fn stat_points_raise_a_stat_one_at_a_time_up_to_the_limit() {
    let mut character = warrior();
    assert!(character.spend_stat_point("st").is_none(), "no stat point yet");
    character.table.stat_point = 2;
    let strength = character.table.st;
    assert!(character.spend_stat_point("st").is_some());
    assert_eq!((character.table.st, character.table.stat_point), (strength + 1, 1));
    assert!(character.spend_stat_point("luck").is_none(), "no such stat");
    character.table.dx = 90;
    assert!(character.spend_stat_point("dx").is_none(), "the stat is at its highest");
    assert_eq!(character.table.stat_point, 1, "nothing was spent");
}

#[test]
fn a_skill_group_is_chosen_from_level_five_and_clearing_skills_gives_the_points_back() {
    let mut character = warrior();
    assert!(character.choose_skill_group(1).is_none(), "level 1 cannot choose");
    character.table.level = 5;
    assert!(character.choose_skill_group(3).is_none(), "groups are 0 to 2");
    let packet = character.choose_skill_group(1).unwrap();
    assert_eq!(packet[0], game_to_client::SKILL_GROUP);
    assert_eq!(character.table.skill_group, 1);
    character.table.skills[5].level = 7;
    let packets = character.clear_skills(None);
    assert_eq!(packets.len(), 2);
    assert_eq!((character.table.skill_point, character.skill_level_of(5)), (4, 0));
}

#[test]
fn game_masters_above_the_lowest_wizard_carry_the_mark_and_are_protected() {
    let mut character = warrior();
    assert_eq!(character.character_add_packet().affect_flag, [0, 0]);
    character.set_gm_level(GmLevel::LOW_WIZARD);
    assert_eq!(character.character_add_packet().affect_flag, [0, 0], "the lowest wizard has no mark");
    character.set_gm_level(GmLevel::IMPLEMENTOR);
    assert_eq!(character.character_add_packet().affect_flag, [1, 0]);
    assert_eq!(character.update_packet().affect_flag, [1, 0]);
    assert_eq!(character.additional_info_packet().pk_mode, 3);
}

#[test]
fn newcomers_are_protected_from_player_attacks_until_the_protect_level() {
    let mut character = warrior(); // level 1
    assert_eq!(character.additional_info_packet().pk_mode, 3);
    character.set_level(30);
    assert_eq!(character.additional_info_packet().pk_mode, 0);
}

#[test]
fn the_main_character_packet_names_the_character_and_its_place() {
    let packet = warrior().main_character_packet();
    assert_eq!((packet.vid, packet.race_num, packet.empire, packet.skill_group), (7, 0, 1, 1));
    assert_eq!((packet.name.to_text_lossy().as_str(), packet.lx, packet.ly), ("Hero", 459_800, 953_900));
}

#[test]
fn the_points_follow_the_class_formulas() {
    let points = warrior().points_packet().points;
    assert_eq!(points[POINT_LEVEL], 1);
    assert_eq!(points[POINT_NEXT_EXP], 300, "experience to leave level 1");
    // Warrior: 600 base hit points + 4 health * 40; 200 base spell points + 3 intelligence * 20.
    assert_eq!((points[POINT_HP], points[POINT_MAX_HP]), (760, 760));
    assert_eq!((points[POINT_SP], points[POINT_MAX_SP]), (260, 260));
    assert_eq!(points[POINT_MAX_STAMINA], 800 + 4 * 5);
    assert_eq!((points[POINT_ST], points[POINT_HT], points[POINT_DX], points[POINT_IQ]), (6, 4, 3, 3));
    assert_eq!((points[POINT_MOV_SPEED], points[POINT_ATT_SPEED]), (100, 100));
    assert_eq!(points[POINT_GOLD], 50);
}

#[test]
fn the_character_appears_as_a_player_at_its_position() {
    let character = warrior();
    let add = character.character_add_packet();
    assert_eq!((add.vid, add.kind, add.x, add.y), (7, 6, 459_800, 953_900));
    let info = character.additional_info_packet();
    assert_eq!((info.vid, info.name.to_text_lossy().as_str(), info.level, info.empire), (7, "Hero", 1, 1));
    assert_eq!(character.update_packet().vid, 7);
}

// --- experience and levels ---------------------------------------------------------------------------

fn kinds(gain: &ExperienceGain) -> Vec<usize> {
    use hyunasf_protocol::wire::WireCodec;
    gain.updates.iter().map(|update| PointChange::decode(&mut &update.bytes[..]).unwrap().kind as usize).collect()
}

#[test]
fn a_small_gain_only_fills_the_bar() {
    let mut character = warrior();
    let gain = character.gain_experience(50, &mut fastrand::Rng::with_seed(1)); // level 1 needs 300
    assert_eq!(kinds(&gain), [POINT_EXP]);
    assert_eq!(gain.new_level, None);
    assert_eq!(character.table.exp, 50);
}

#[test]
fn each_quarter_of_the_bar_gives_a_step_and_a_stat_point() {
    let mut character = warrior();
    let gain = character.gain_experience(160, &mut fastrand::Rng::with_seed(2)); // more than half of 300
    assert_eq!(kinds(&gain), [POINT_STAT, POINT_LEVEL_STEP, POINT_STAT, POINT_LEVEL_STEP, POINT_EXP]);
    assert_eq!((character.table.level_step, character.table.stat_point), (2, 2));
    // The level step is shown to everybody around, the stat point only to the player.
    assert_eq!(gain.updates.iter().map(|update| update.to_others).collect::<Vec<_>>(), [false, true, false, true, false]);
}

#[test]
fn a_full_bar_is_a_new_level_with_the_rest_carried_over() {
    let mut character = warrior();
    let before = character.max_hit_points();
    let gain = character.gain_experience(350, &mut fastrand::Rng::with_seed(3)); // 300 needed, 50 left over
    assert_eq!(gain.new_level, Some(2));
    assert_eq!((character.table.level, character.table.level_step), (2, 0));
    assert_eq!(character.table.exp, 50, "the rest counts towards the next level");
    assert!(character.max_hit_points() >= before + 36 && character.max_hit_points() <= before + 44);
    assert_eq!(character.vitals.snapshot().hit_points, character.max_hit_points(), "a new level heals completely");
    assert_eq!(character.table.stat_point, 3, "three stat points for the three first steps");
    let kinds = kinds(&gain);
    assert!(kinds.contains(&POINT_LEVEL) && kinds.contains(&POINT_NEXT_EXP) && kinds.contains(&POINT_MAX_HP));
    assert_eq!(*kinds.last().unwrap(), POINT_EXP);
}

#[test]
fn skill_points_come_from_level_five_and_nothing_beyond_the_highest_level() {
    let mut character = warrior();
    character.set_level(4);
    character.gain_experience(u32::MAX / 4, &mut fastrand::Rng::with_seed(4));
    assert!(character.table.level >= 5 && character.table.skill_point >= 1, "level {}", character.table.level);
    character.set_level(PLAYER_MAX_LEVEL);
    let gain = character.gain_experience(1_000_000, &mut fastrand::Rng::with_seed(5));
    assert!(gain.updates.is_empty() && character.table.level == PLAYER_MAX_LEVEL);
}

#[test]
fn items_join_a_stack_with_room_or_take_a_free_cell() {
    use hyunasf_protocol::generated::constants::ITEM_FLAG_STACKABLE;
    use hyunasf_protocol::generated::tables::{ItemIDRangeTable, ItemTable};
    let tables = BootTables { items: [(27001, ItemTable { vnum: 27001, size: 1, flags: ITEM_FLAG_STACKABLE, ..ItemTable::default() })].into(), ..BootTables::default() };
    let ids = ItemIdAllocator::default();
    ids.set_range(&ItemIDRangeTable { min: 100, max: 200, usable_item_id_min: 100 });
    let mut character = warrior();
    let (_, first) = character.give_new_item(27001, 2, crate::item_attributes::NewItemBonuses::Addon, &ids, Some(&tables), &mut fastrand::Rng::with_seed(1)).unwrap();
    assert_eq!((first[0].count, first[0].window), (2, WINDOW_INVENTORY));
    let (_, second) = character.give_new_item(27001, 3, crate::item_attributes::NewItemBonuses::Addon, &ids, Some(&tables), &mut fastrand::Rng::with_seed(1)).unwrap();
    assert_eq!((second[0].count, second[0].id), (5, first[0].id), "the same stack grew");
    assert_eq!(character.give_new_item(99999, 1, crate::item_attributes::NewItemBonuses::Addon, &ids, Some(&tables), &mut fastrand::Rng::with_seed(1)).unwrap_err(), "item does not exist");
}

// --- potions -------------------------------------------------------------------------------------------

fn potion_tables() -> BootTables {
    use hyunasf_protocol::generated::constants::{ITEM_FLAG_STACKABLE, ITEM_USE, USE_POTION};
    use hyunasf_protocol::generated::tables::ItemTable;
    let potion = ItemTable { vnum: 27001, size: 1, flags: ITEM_FLAG_STACKABLE, kind: ITEM_USE as u8, sub_type: USE_POTION as u8, values: [300, 0, 0, 0, 0, 0], ..ItemTable::default() };
    BootTables { items: [(27001, potion)].into(), ..BootTables::default() }
}

fn use_cell(character: &mut PlayerCharacter, tables: &BootTables) -> ItemChange {
    character.use_item(&ItemPos { window_type: WINDOW_INVENTORY, cell: 3 }, Some(tables), &ItemUseRegistry::standard())
}

#[test]
fn a_potion_is_used_up_one_by_one_and_heals_second_by_second() {
    let tables = potion_tables();
    let mut character = warrior();
    character.inventory.put(PlayerItem { id: 900, window: WINDOW_INVENTORY, pos: 3, vnum: 27001, count: 2, ..PlayerItem::default() });
    let max = character.max_hit_points();
    character.vitals.take_damage(max - 100); // 100 hit points left

    let first = use_cell(&mut character, &tables);
    assert_eq!(first.saves.len(), 1, "the stack shrinks and is stored");
    assert_eq!(first.saves[0].count, 1);
    assert_eq!(first.shown_to_all.len(), 1, "the red sparkle");
    // The pool of 300 empties by at most seven percent of the maximum a second.
    let tick = character.recovery_tick();
    assert_eq!(tick.len(), 3, "the hit point change and the two pools");
    let healed_first = character.vitals.snapshot().hit_points - 100;
    assert_eq!(healed_first, (max * 7 / 100).min(300));
    while character.is_recovering() {
        character.recovery_tick();
    }
    assert_eq!(character.vitals.snapshot().hit_points, 100 + 300, "exactly the 300 of the potion in the end");

    // The last potion is gone for good.
    let second = use_cell(&mut character, &tables);
    assert_eq!(second.destroys, [900]);
    assert!(character.inventory.get((WINDOW_INVENTORY, 3)).is_none());
}

#[test]
fn a_potion_is_not_used_by_somebody_who_does_not_need_it() {
    let tables = potion_tables();
    let mut character = warrior();
    character.inventory.put(PlayerItem { id: 901, window: WINDOW_INVENTORY, pos: 3, vnum: 27001, count: 1, ..PlayerItem::default() });
    let change = use_cell(&mut character, &tables); // full health
    assert!(change.saves.is_empty() && change.destroys.is_empty() && change.packets.is_empty());
    assert_eq!(character.inventory.get((WINDOW_INVENTORY, 3)).map(|item| item.count), Some(1));
    // The dead cannot drink either.
    character.vitals.take_damage(10_000_000);
    assert!(use_cell(&mut character, &tables).packets.is_empty());
}

#[test]
fn a_speed_potion_raises_the_speed_until_it_runs_out_and_cannot_be_drunk_twice() {
    use hyunasf_protocol::generated::constants::{ITEM_USE, USE_ABILITY_UP};
    use hyunasf_protocol::generated::tables::ItemTable;
    let potion = ItemTable { vnum: 27100, size: 1, kind: ITEM_USE as u8, sub_type: USE_ABILITY_UP as u8, values: [7, 2, 10, 0, 0, 0], ..ItemTable::default() };
    let tables = BootTables { items: [(27100, potion)].into(), ..BootTables::default() };
    let mut character = warrior();
    character.inventory.put(PlayerItem { id: 910, window: WINDOW_INVENTORY, pos: 3, vnum: 27100, count: 3, ..PlayerItem::default() });

    let first = use_cell(&mut character, &tables);
    assert_eq!(first.packets.len(), 3, "the affect entry, the new attack speed and the smaller stack");
    assert_eq!(character.points_packet().points[POINT_ATT_SPEED], 110);
    // A second one is refused and stays in the bag.
    let second = use_cell(&mut character, &tables);
    assert_eq!(second.info_line, Some("[LS;99]"));
    assert_eq!(character.inventory.get((WINDOW_INVENTORY, 3)).map(|item| item.count), Some(2));
    // After its two seconds the bonus is gone and the client is told.
    assert!(character.is_recovering());
    character.recovery_tick();
    assert_eq!(character.recovery_tick().len(), 2, "affect removal and the plain speed");
    assert_eq!(character.points_packet().points[POINT_ATT_SPEED], 100);
    assert!(!character.is_recovering());
}

// --- dropping and destroying items ---------------------------------------------------------------------

#[test]
fn a_stack_is_split_when_part_of_it_is_dropped_and_the_whole_item_goes_when_all_is() {
    let tables = potion_tables();
    let mut character = warrior();
    character.inventory.put(PlayerItem { id: 910, window: WINDOW_INVENTORY, pos: 3, vnum: 27001, count: 10, sockets: [5, 0, 0, 0, 0, 0], ..PlayerItem::default() });
    let cell = ItemPos { window_type: WINDOW_INVENTORY, cell: 3 };
    let (dropped, change) = character.take_item_to_drop(&cell, 4, Some(&tables)).unwrap();
    assert_eq!((dropped.count, dropped.sockets[0]), (4, 5), "the dropped part keeps what the item had");
    assert_eq!(change.saves[0].count, 6);
    assert!(change.destroys.is_empty());
    let (rest, change) = character.take_item_to_drop(&cell, 0, Some(&tables)).unwrap();
    assert_eq!(rest.count, 6, "count 0 means everything");
    assert_eq!(change.destroys, [910]);
    assert!(character.inventory.get((WINDOW_INVENTORY, 3)).is_none());
}

#[test]
fn items_that_may_not_be_dropped_stay_and_gold_is_dropped_only_up_to_the_purse() {
    use hyunasf_protocol::generated::constants::ITEM_ANTIFLAG_DROP;
    use hyunasf_protocol::generated::tables::ItemTable;
    let tables = BootTables { items: [(5, ItemTable { vnum: 5, size: 1, anti_flags: ITEM_ANTIFLAG_DROP, ..ItemTable::default() })].into(), ..BootTables::default() };
    let mut character = warrior();
    character.inventory.put(PlayerItem { id: 911, window: WINDOW_INVENTORY, pos: 4, vnum: 5, count: 1, ..PlayerItem::default() });
    let refused = character.take_item_to_drop(&ItemPos { window_type: WINDOW_INVENTORY, cell: 4 }, 1, Some(&tables)).unwrap_err();
    assert_eq!(refused.info_line, Some("[LS;442]"));
    assert!(character.inventory.get((WINDOW_INVENTORY, 4)).is_some());
    // The fake character has 50 gold.
    assert!(character.take_gold_to_drop(51).is_none());
    assert!(character.take_gold_to_drop(0).is_none());
    assert!(character.take_gold_to_drop(20).is_some());
    assert_eq!(character.table.gold, 30);
}

#[test]
fn a_dropped_item_comes_back_as_it_was_and_destroying_removes_it() {
    let tables = potion_tables();
    let ids = ItemIdAllocator::default();
    ids.set_range(&hyunasf_protocol::generated::tables::ItemIDRangeTable { min: 100, max: 200, usable_item_id_min: 100 });
    let mut character = warrior();
    let item = PlayerItem { id: 912, window: WINDOW_INVENTORY, pos: 3, vnum: 27001, count: 1, sockets: [7, 0, 0, 0, 0, 0], ..PlayerItem::default() };
    character.inventory.put(item.clone());
    let (dropped, _) = character.take_item_to_drop(&ItemPos { window_type: WINDOW_INVENTORY, cell: 3 }, 0, Some(&tables)).unwrap();
    let (_, saves) = character.receive_item(dropped, &ids, Some(&tables)).unwrap();
    assert_eq!(saves[0].sockets[0], 7, "the sockets are kept");
    assert_ne!(saves[0].id, 912, "it is a new row in the db");
    let change = character.destroy_item(&ItemPos { window_type: WINDOW_INVENTORY, cell: saves[0].pos });
    assert_eq!(change.destroys, [saves[0].id]);
}

// --- skills --------------------------------------------------------------------------------------------

fn skill_tables() -> BootTables {
    use hyunasf_protocol::generated::tables::SkillTable;
    let skill = |vnum: u32, kind: u8| (vnum, SkillTable { vnum, kind, max_level: 20, level_limit: 1, ..SkillTable::default() });
    BootTables { skills: [skill(1, 1), skill(121, 0)].into(), ..BootTables::default() }
}

#[test]
fn a_skill_point_raises_a_skill_and_tells_the_client() {
    use hyunasf_protocol::generated::game_to_client::SkillLevel;
    let tables = skill_tables();
    let mut character = warrior(); // skill group 1
    character.table.skill_point = 2;
    let packets = character.skill_level_up(1, Some(&tables), &mut fastrand::Rng::with_seed(1)).unwrap();
    assert_eq!(packets.len(), 2, "the point change and all skill levels");
    assert_eq!((character.table.skills[1].level, character.table.skill_point), (1, 1));
    let levels = SkillLevel::decode(&mut &packets[1][..]).unwrap();
    assert_eq!(levels.skills[1].level, 1);
    // Without points nothing happens; an unknown skill is refused.
    character.table.skill_point = 0;
    assert_eq!(character.skill_level_up(1, Some(&tables), &mut fastrand::Rng::with_seed(2)).unwrap_err(), SkillUpRefusal::NoSkillPoint);
    assert_eq!(character.skill_level_up(77, Some(&tables), &mut fastrand::Rng::with_seed(3)).unwrap_err(), SkillUpRefusal::NoSuchSkill);
}

#[test]
fn taking_a_skill_group_clears_class_skills_but_keeps_support_skills() {
    let tables = skill_tables();
    let mut character = warrior();
    character.table.skills[1].level = 5;
    character.table.skills[121].level = 3;
    let packets = character.set_skill_group(2, Some(&tables));
    assert_eq!(character.table.skill_group, 2);
    assert_eq!((character.table.skills[1].level, character.table.skills[121].level), (0, 3));
    assert_eq!(packets.len(), 2, "the main character (it carries the group) and the skill levels");
    assert_eq!(character.set_skill_points(7).len(), <PointChange as WireCodec>::WIRE_SIZE);
}

#[test]
fn a_buff_shows_in_the_effect_list_the_look_and_the_points_until_it_ends() {
    let mut character = warrior();
    let effects = [SkillEffect::Timed { apply_on: POINT_ATT_SPEED as u8, amount: 20, flag: 3, duration_seconds: 2, sp_cost: 0, replaces: true }];
    let packets = character.apply_skill_effects(7, &effects);
    assert_eq!(packets[0][0], game_to_client::AFFECT_ADD, "the client lists the effect first");
    assert_eq!(character.affect_flags()[0] & (1 << 2), 1 << 2, "flag 3 is bit 2");
    assert_eq!(character.update_packet().attack_speed, 120);
    assert!(character.has_affect(7));

    // Casting again replaces the effect instead of stacking it.
    let again = character.apply_skill_effects(7, &effects);
    assert_eq!(again[0][0], game_to_client::AFFECT_REMOVE);
    assert_eq!(character.update_packet().attack_speed, 120);

    character.recovery_tick();
    let ended = character.recovery_tick();
    assert_eq!(ended[0][0], game_to_client::AFFECT_REMOVE);
    assert_eq!(character.affect_flags()[0] & (1 << 2), 0);
    assert_eq!(character.update_packet().attack_speed, 100);
}

#[test]
fn a_buff_of_the_attack_grade_makes_hits_stronger_and_a_heal_fills_the_health() {
    let mut character = warrior();
    let plain = character.attacker_profile(None).expect("fists are fine").attack_grade;
    character.apply_skill_effects(7, &[SkillEffect::Timed { apply_on: POINT_ATT_GRADE_BONUS as u8, amount: 30, flag: 0, duration_seconds: 60, sp_cost: 0, replaces: true }]);
    assert_eq!(character.attacker_profile(None).unwrap().attack_grade, plain + 30);

    let before = character.vitals.take_damage(50).expect("hurt").hit_points;
    let packets = character.apply_skill_effects(9, &[SkillEffect::Immediate { point: POINT_HP as u8, amount: 20 }]);
    assert_eq!(character.vitals.snapshot().hit_points, before + 20);
    assert_eq!(packets.len(), 1);
}

#[test]
fn the_character_window_follows_the_buffs() {
    let mut character = warrior();
    let before = character.points_packet().points;
    assert!(before[POINT_ATT_GRADE] > 0 && before[POINT_DEF_GRADE] > 0, "the window shows attack and defense");
    let buffs = [
        SkillEffect::Timed { apply_on: POINT_ATT_GRADE_BONUS as u8, amount: 40, flag: 0, duration_seconds: 60, sp_cost: 0, replaces: true },
        SkillEffect::Timed { apply_on: POINT_DEF_GRADE_BONUS as u8, amount: 25, flag: 0, duration_seconds: 60, sp_cost: 0, replaces: false },
        SkillEffect::Timed { apply_on: POINT_CRITICAL_PCT as u8, amount: 7, flag: 0, duration_seconds: 60, sp_cost: 0, replaces: false },
    ];
    let packets = character.apply_skill_effects(4, &buffs);
    // Every buff sends its list entry and the points it moves (attack; defense with its two companions; critical).
    assert!(packets.len() > 3 + 1 + 3);
    let after = character.points_packet().points;
    assert_eq!(after[POINT_ATT_GRADE], before[POINT_ATT_GRADE] + 40);
    assert_eq!(after[POINT_DEF_GRADE], before[POINT_DEF_GRADE] + 25);
    assert_eq!(after[POINT_CRITICAL_PCT], 7);
    assert_eq!(character.attacker_profile(None).unwrap().critical_percent, 7);
}

#[test]
fn wind_boots_are_worn_in_a_unique_cell_and_give_their_speed() {
    use hyunasf_protocol::generated::constants::{ITEM_UNIQUE, WEARABLE_UNIQUE};
    use hyunasf_protocol::generated::tables::{ItemApply, ItemTable, PlayerItem};
    let mut boots = ItemTable { vnum: 72702, kind: ITEM_UNIQUE as u8, wear_flags: WEARABLE_UNIQUE, size: 1, ..ItemTable::default() };
    boots.applies[0] = ItemApply { kind: 8, value: 60 };
    let tables = BootTables { items: [(72702, boots)].into(), ..BootTables::default() };
    let mut character = warrior();
    character.inventory.load(vec![PlayerItem { id: 1, window: WINDOW_INVENTORY, pos: 3, vnum: 72702, count: 1, ..PlayerItem::default() }, PlayerItem { id: 2, window: WINDOW_INVENTORY, pos: 4, vnum: 72702, count: 1, ..PlayerItem::default() }], Some(&tables));
    let cell = |cell| ItemPos { window_type: WINDOW_INVENTORY, cell };

    let change = character.use_item(&cell(3), Some(&tables), &ItemUseRegistry::standard());
    assert_eq!(change.saves.len(), 1, "the boots were worn");
    assert_eq!((change.saves[0].window, change.saves[0].pos), (WINDOW_EQUIPMENT, 7));
    assert_eq!(character.update_packet().moving_speed, 160, "the sixty percent of the boots");
    assert!(change.appearance_changed, "the ones in sight see the new speed");
    // A second pair goes to the second unique cell.
    let second = character.use_item(&cell(4), Some(&tables), &ItemUseRegistry::standard());
    assert_eq!((second.saves[0].window, second.saves[0].pos), (WINDOW_EQUIPMENT, 8));
}

#[test]
fn an_effect_can_be_ended_by_the_key_the_client_list_uses() {
    let mut character = warrior();
    character.apply_skill_effects(3, &[SkillEffect::Timed { apply_on: POINT_ATT_SPEED as u8, amount: 20, flag: 14, duration_seconds: 60, sp_cost: 0, replaces: true }]);
    assert!(character.remove_affects_by_client_key(99).is_empty(), "no such effect");
    // The client lists a look effect by its bit: flag 14 is bit 13.
    let packets = character.remove_affects_by_client_key(13);
    assert_eq!(packets[0][0], game_to_client::AFFECT_REMOVE);
    assert!(!character.has_affect(3));
    assert_eq!(character.update_packet().attack_speed, 100);
}

#[test]
fn a_sun_elixir_fills_the_health_by_itself_until_it_is_empty() {
    use hyunasf_protocol::generated::tables::{ItemTable, ItemIDRangeTable, PlayerItem};
    let mut elixir = ItemTable { vnum: 72723, size: 1, ..ItemTable::default() };
    elixir.values[0] = 300;
    let tables = BootTables { items: [(72723, elixir)].into(), ..BootTables::default() };
    let ids = ItemIdAllocator::default();
    ids.set_range(&ItemIDRangeTable { min: 100, max: 200, usable_item_id_min: 100 });
    let mut character = warrior();
    character.inventory.load(vec![PlayerItem { id: 1, window: WINDOW_INVENTORY, pos: 3, vnum: 72723, count: 2, ..PlayerItem::default() }], Some(&tables));
    let cell = ItemPos { window_type: WINDOW_INVENTORY, cell: 3 };

    // Switched on: one elixir is split off, the effect appears in the list.
    let on = character.toggle_auto_recovery(&cell, &ids, Some(&tables)).expect("an elixir");
    assert!(character.has_affect(crate::auto_recovery::AFFECT_AUTO_HP_RECOVERY));
    assert_eq!(on.saves.len(), 2, "the rest of the stack and the running elixir are stored");
    assert!(toggle_target_is_active(&character, &on), "the running elixir is marked on");
    // Nothing is missing yet, so nothing was drawn.
    assert!(character.auto_recovery_tick(Some(&tables)).saves.is_empty());

    // Hurt: the elixir pours its store into the pool, 100 for each missing 100.
    character.vitals.take_damage(100).expect("hurt");
    let drawn = character.auto_recovery_tick(Some(&tables));
    assert_eq!(drawn.saves.len(), 1);
    assert_eq!(drawn.saves[0].sockets[crate::auto_recovery::SOCKET_USED], 100);
    assert!(character.is_recovering());

    // More damage than the store holds: the elixir is used up and its effect ends on the next second.
    character.vitals.take_damage(500).expect("hurt");
    let empty = character.auto_recovery_tick(Some(&tables));
    assert_eq!(empty.destroys.len(), 1, "the elixir is gone");
    let ended = character.auto_recovery_tick(Some(&tables));
    assert!(!character.has_affect(crate::auto_recovery::AFFECT_AUTO_HP_RECOVERY));
    assert!(!ended.packets.is_empty(), "the client drops the effect from its list");
}

fn toggle_target_is_active(character: &PlayerCharacter, change: &ItemChange) -> bool {
    change.saves.iter().any(|item| item.sockets[crate::auto_recovery::SOCKET_ACTIVE] == 1 && character.inventory.slot_of_id(item.id).is_some())
}

#[test]
fn using_a_running_elixir_again_switches_it_off() {
    use hyunasf_protocol::generated::tables::{ItemTable, ItemIDRangeTable, PlayerItem};
    let mut elixir = ItemTable { vnum: 72727, size: 1, ..ItemTable::default() };
    elixir.values[0] = 1000;
    let tables = BootTables { items: [(72727, elixir)].into(), ..BootTables::default() };
    let ids = ItemIdAllocator::default();
    ids.set_range(&ItemIDRangeTable { min: 100, max: 200, usable_item_id_min: 100 });
    let mut character = warrior();
    character.inventory.load(vec![PlayerItem { id: 1, window: WINDOW_INVENTORY, pos: 3, vnum: 72727, count: 1, ..PlayerItem::default() }], Some(&tables));
    let cell = ItemPos { window_type: WINDOW_INVENTORY, cell: 3 };
    character.toggle_auto_recovery(&cell, &ids, Some(&tables));
    assert!(character.has_affect(crate::auto_recovery::AFFECT_AUTO_SP_RECOVERY), "a moon elixir fills the spell points");
    character.toggle_auto_recovery(&cell, &ids, Some(&tables));
    assert!(!character.has_affect(crate::auto_recovery::AFFECT_AUTO_SP_RECOVERY));
    assert_eq!(character.inventory.get((WINDOW_INVENTORY, 3)).map(|item| item.sockets[0]), Some(0), "the elixir is marked off");
}

#[test]
fn a_part_of_a_stack_moves_to_a_free_cell_and_stacks_of_a_kind_join() {
    use hyunasf_protocol::generated::constants::{ITEM_ANTIFLAG_STACK, ITEM_FLAG_STACKABLE};
    use hyunasf_protocol::generated::game_to_client::ItemSet;
    use hyunasf_protocol::generated::tables::{ItemIDRangeTable, ItemTable, PlayerItem};
    let potion = ItemTable { vnum: 27001, size: 1, flags: ITEM_FLAG_STACKABLE, ..ItemTable::default() };
    let sword = ItemTable { vnum: 19, size: 2, ..ItemTable::default() };
    let unstackable = ItemTable { vnum: 50300, size: 1, flags: ITEM_FLAG_STACKABLE, anti_flags: ITEM_ANTIFLAG_STACK, ..ItemTable::default() };
    let tables = BootTables { items: [(27001, potion), (19, sword), (50300, unstackable)].into(), ..BootTables::default() };
    let ids = ItemIdAllocator::default();
    ids.set_range(&ItemIDRangeTable { min: 500, max: 501, usable_item_id_min: 500 });
    let mut character = warrior();
    let carried = |id, pos, vnum, count| PlayerItem { id, window: WINDOW_INVENTORY, pos, vnum, count, ..PlayerItem::default() };
    character.inventory.load(vec![carried(1, 0, 27001, 20), carried(2, 1, 19, 1), carried(3, 2, 27001, 195), carried(4, 3, 50300, 5)], Some(&tables));
    let cell = |cell| ItemPos { window_type: WINDOW_INVENTORY, cell };
    let stacks = |character: &PlayerCharacter| {
        let mut stacks: Vec<(u32, u16, u32)> = [0u16, 1, 2, 3, 6, 10, 11].iter().filter_map(|pos| character.inventory.get((WINDOW_INVENTORY, *pos))).map(|item| (item.id, item.pos, item.count)).collect();
        stacks.sort();
        stacks
    };

    // Seven of the twenty go to a free cell as a stack of their own, with a new id; both stacks are told and stored.
    let split = character.move_item(&cell(0), &cell(10), 7, &ids, Some(&tables));
    assert_eq!(split.saves.iter().map(|item| (item.id, item.pos, item.count)).collect::<Vec<_>>(), [(1, 0, 13), (500, 10, 7)]);
    assert_eq!(split.packets.len(), 2);
    assert!(split.destroys.is_empty());
    // A cell the sword covers takes nothing, and nothing is lost.
    let blocked = character.move_item(&cell(0), &cell(6), 3, &ids, Some(&tables));
    assert!(blocked.packets.is_empty() && blocked.saves.is_empty());
    // As many as there are, or zero, moves the whole stack: no new item.
    let whole = character.move_item(&cell(10), &cell(11), 7, &ids, Some(&tables));
    assert_eq!(whole.saves.iter().map(|item| (item.id, item.pos, item.count)).collect::<Vec<_>>(), [(500, 11, 7)]);
    // Onto a stack of its kind a stack is added as far as that one has room (200 at most).
    let partly = character.move_item(&cell(11), &cell(2), 0, &ids, Some(&tables));
    assert_eq!(partly.saves.iter().map(|item| (item.id, item.count)).collect::<Vec<_>>(), [(500, 2), (3, 200)]);
    let full = character.move_item(&cell(11), &cell(2), 0, &ids, Some(&tables));
    assert!(full.packets.is_empty(), "a full stack takes nothing");
    // A stack that is used up disappears for good.
    let joined = character.move_item(&cell(11), &cell(0), 0, &ids, Some(&tables));
    assert_eq!((joined.destroys.clone(), joined.saves.iter().map(|item| (item.id, item.count)).collect::<Vec<_>>()), (vec![500], vec![(1, 15)]));
    let chosen = character.move_item(&cell(0), &cell(11), 5, &ids, Some(&tables));
    assert_eq!(chosen.saves.iter().map(|item| (item.id, item.pos, item.count)).collect::<Vec<_>>(), [(1, 0, 10), (501, 11, 5)]);
    assert_eq!(stacks(&character), [(1, 0, 10), (2, 1, 1), (3, 2, 200), (4, 3, 5), (501, 11, 5)]);
    // Without an id left a stack is not parted; what may not be stacked moves as a whole.
    assert!(character.move_item(&cell(0), &cell(10), 4, &ids, Some(&tables)).packets.is_empty());
    let moved = character.move_item(&cell(3), &cell(10), 2, &ids, Some(&tables));
    assert_eq!(moved.saves.iter().map(|item| (item.id, item.pos, item.count)).collect::<Vec<_>>(), [(4, 10, 5)]);
    // An item given to the character arrives marked as new; one that only moved does not.
    let (packets, _) = character.give_new_item(27001, 1, crate::item_attributes::NewItemBonuses::Addon, &ids, Some(&tables), &mut fastrand::Rng::with_seed(1)).unwrap();
    assert!(ItemSet::decode(&mut &packets[0][..]).unwrap().highlight);
    let moved_packets = character.move_item(&cell(10), &cell(3), 0, &ids, Some(&tables)).packets;
    assert!(moved_packets.iter().filter_map(|packet| ItemSet::decode(&mut &packet[..]).ok()).all(|set| !set.highlight));
}

#[test]
fn a_stone_put_on_a_carried_weapon_is_used_up_and_fills_a_socket_or_breaks() {
    use hyunasf_protocol::generated::constants::{ITEM_METIN, ITEM_WEAPON, WEARABLE_WEAPON};
    use hyunasf_protocol::generated::tables::{ItemTable, PlayerItem};
    use crate::stone_setting::{BROKEN_LINE, BROKEN_STONE_VNUM, NO_FREE_SOCKET_LINE, SET_LINE};
    let sword = ItemTable { vnum: 19, size: 2, kind: ITEM_WEAPON as u8, wear_flags: WEARABLE_WEAPON, ..ItemTable::default() };
    let stone = |vnum, kind_value| ItemTable { vnum, size: 1, kind: ITEM_METIN as u8, wear_flags: WEARABLE_WEAPON, values: [0, 0, 0, 0, 0, kind_value], ..ItemTable::default() };
    let tables = BootTables { items: [(19, sword), (28030, stone(28030, 17)), (28031, stone(28031, 18)), (28032, stone(28032, 19))].into(), ..BootTables::default() };
    let carried = |id, pos, vnum| PlayerItem { id, window: WINDOW_INVENTORY, pos, vnum, count: 1, ..PlayerItem::default() };
    let cell = |cell| ItemPos { window_type: WINDOW_INVENTORY, cell };
    let mut random = fastrand::Rng::with_seed(1);
    let (mut held, mut broken) = (0, 0);
    // Whatever the dice say, the stone is gone and the first free socket is taken.
    for _ in 0..40 {
        let mut character = warrior();
        character.inventory.load(vec![PlayerItem { sockets: [1, 1, 0, 0, 0, 0], ..carried(1, 0, 19) }, carried(2, 1, 28030)], Some(&tables));
        let change = character.use_item_on_item(&cell(1), &cell(0), Some(&tables), &ItemIdAllocator::default(), &mut random);
        let socket = character.inventory.get((WINDOW_INVENTORY, 0)).unwrap().sockets[0];
        match (change.info_line, socket) {
            (Some(SET_LINE), 28030) => held += 1,
            (Some(BROKEN_LINE), socket) if socket == BROKEN_STONE_VNUM as i32 => broken += 1,
            other => panic!("line and socket do not agree: {other:?}"),
        }
        assert_eq!((change.destroys.clone(), change.saves.len(), change.packets.len()), (vec![2], 1, 2));
        assert!(character.inventory.get((WINDOW_INVENTORY, 1)).is_none());
    }
    assert!(held > 0 && broken > 0, "{held} held, {broken} broke");
    // A sword without a free socket keeps the stone; so does a worn one, and a stone on itself does nothing.
    let mut character = warrior();
    character.inventory.load(vec![PlayerItem { sockets: [28031, 28032, 0, 0, 0, 0], ..carried(1, 0, 19) }, carried(2, 1, 28030), PlayerItem { window: WINDOW_EQUIPMENT, pos: u16::from(equipment::WEAR_WEAPON), sockets: [1, 1, 1, 0, 0, 0], ..carried(3, 0, 19) }], Some(&tables));
    let refused = character.use_item_on_item(&cell(1), &cell(0), Some(&tables), &ItemIdAllocator::default(), &mut random);
    assert_eq!((refused.info_line, refused.packets.len(), refused.destroys.len()), (Some(NO_FREE_SOCKET_LINE), 0, 0));
    let worn_cell = inventory::client_cell((WINDOW_EQUIPMENT, u16::from(equipment::WEAR_WEAPON)));
    let on_worn = character.use_item_on_item(&cell(1), &worn_cell, Some(&tables), &ItemIdAllocator::default(), &mut random);
    let on_itself = character.use_item_on_item(&cell(1), &cell(1), Some(&tables), &ItemIdAllocator::default(), &mut random);
    let sword_on_stone = character.use_item_on_item(&cell(0), &cell(1), Some(&tables), &ItemIdAllocator::default(), &mut random);
    for nothing in [on_worn, on_itself, sword_on_stone] {
        assert!(nothing.info_line.is_none() && nothing.packets.is_empty() && nothing.saves.is_empty() && nothing.destroys.is_empty());
    }
    assert!(character.inventory.get((WINDOW_INVENTORY, 1)).is_some());
}

#[test]
fn a_stone_remover_gives_the_stones_back_and_leaves_broken_pieces() {
    use hyunasf_protocol::generated::constants::{ITEM_FLAG_REFINEABLE, ITEM_FLAG_STACKABLE, ITEM_METIN, ITEM_USE, ITEM_WEAPON, USE_DETACHMENT, WEARABLE_WEAPON};
    use hyunasf_protocol::generated::tables::{ItemIDRangeTable, ItemTable, PlayerItem};
    use crate::stone_setting::{BROKEN_STONE_VNUM, NO_STONES_LINE};
    let sword = ItemTable { vnum: 19, size: 2, kind: ITEM_WEAPON as u8, wear_flags: WEARABLE_WEAPON, flags: ITEM_FLAG_REFINEABLE, ..ItemTable::default() };
    let plain_sword = ItemTable { vnum: 29, flags: 0, ..sword.clone() };
    let stone = |vnum| ItemTable { vnum, size: 1, kind: ITEM_METIN as u8, flags: ITEM_FLAG_STACKABLE, ..ItemTable::default() };
    let remover = ItemTable { vnum: 25100, size: 1, kind: ITEM_USE as u8, sub_type: USE_DETACHMENT as u8, flags: ITEM_FLAG_STACKABLE, ..ItemTable::default() };
    let tables = BootTables { items: [(19, sword), (29, plain_sword), (28030, stone(28030)), (28031, stone(28031)), (BROKEN_STONE_VNUM, stone(BROKEN_STONE_VNUM)), (25100, remover)].into(), ..BootTables::default() };
    let ids = ItemIdAllocator::default();
    ids.set_range(&ItemIDRangeTable { min: 500, max: 599, usable_item_id_min: 500 });
    let carried = |id, pos, vnum, count| PlayerItem { id, window: WINDOW_INVENTORY, pos, vnum, count, ..PlayerItem::default() };
    let cell = |cell| ItemPos { window_type: WINDOW_INVENTORY, cell };
    let mut random = fastrand::Rng::with_seed(1);

    let mut character = warrior();
    let stoned = [28030, BROKEN_STONE_VNUM as i32, 28031, 0, 0, 0];
    character.inventory.load(vec![PlayerItem { sockets: stoned, ..carried(1, 0, 19, 1) }, carried(2, 2, 25100, 2), carried(3, 3, 28030, 4)], Some(&tables));
    let change = character.use_item_on_item(&cell(2), &cell(0), Some(&tables), &ids, &mut random);
    let broken = BROKEN_STONE_VNUM as i32;
    assert_eq!(character.inventory.get((WINDOW_INVENTORY, 0)).unwrap().sockets, [broken, broken, broken, 0, 0, 0]);
    assert_eq!(character.inventory.count_of(28030), 5, "the stone joins its stack");
    assert_eq!(character.inventory.count_of(28031), 1);
    assert_eq!(character.inventory.count_of(25100), 1, "one remover is used up");
    assert!(change.to_ground.is_empty());

    // Nothing to take out: a line, and the remover stays. An item without the refinable flag: silence.
    let again = character.use_item_on_item(&cell(2), &cell(0), Some(&tables), &ids, &mut random);
    assert_eq!((again.info_line, character.inventory.count_of(25100)), (Some(NO_STONES_LINE), 1));
    character.inventory.put(PlayerItem { sockets: stoned, ..carried(9, 10, 29, 1) });
    let plain = character.use_item_on_item(&cell(2), &cell(10), Some(&tables), &ids, &mut random);
    assert!(plain.info_line.is_none() && plain.packets.is_empty());

    // A worn sword gives its stones too; with the inventory full they fall to the ground, still the character's.
    let mut worn = warrior();
    let filler = (0..180u16).filter(|pos| *pos != 1).map(|pos| carried(100 + u32::from(pos), pos, 25100, 1));
    let sword_cell = u16::from(equipment::WEAR_WEAPON);
    worn.inventory.load(filler.chain([carried(1, 1, 25100, 1), PlayerItem { window: WINDOW_EQUIPMENT, pos: sword_cell, sockets: stoned, ..carried(2, 0, 19, 1) }]).collect(), Some(&tables));
    let worn_cell = inventory::client_cell((WINDOW_EQUIPMENT, sword_cell));
    let change = worn.use_item_on_item(&cell(1), &worn_cell, Some(&tables), &ItemIdAllocator::default(), &mut random);
    assert_eq!(change.to_ground.iter().map(|item| (item.vnum, item.count)).collect::<Vec<_>>(), [(28030, 1), (28031, 1)]);
    assert_eq!(worn.inventory.get((WINDOW_EQUIPMENT, sword_cell)).unwrap().sockets[0], BROKEN_STONE_VNUM as i32);
}

#[test]
fn costumes_are_worn_over_the_gear_and_a_weapon_costume_needs_its_kind_of_weapon() {
    use hyunasf_protocol::generated::constants::{COSTUME_BODY, COSTUME_HAIR, COSTUME_WEAPON, ITEM_COSTUME, ITEM_WEAPON, WEAPON_DAGGER, WEAPON_SWORD, WEARABLE_WEAPON};
    use hyunasf_protocol::generated::tables::{ItemTable, PlayerItem};
    let costume = |vnum, sub_type: u32, look_value| ItemTable { vnum, size: 1, kind: ITEM_COSTUME as u8, sub_type: sub_type as u8, values: [0, 0, 0, look_value, 0, 0], ..ItemTable::default() };
    let weapon = |vnum, sub_type: u32| ItemTable { vnum, size: 1, kind: ITEM_WEAPON as u8, sub_type: sub_type as u8, wear_flags: WEARABLE_WEAPON, ..ItemTable::default() };
    let tables = BootTables { items: [(41003, costume(41003, COSTUME_BODY, 0)), (45003, costume(45003, COSTUME_HAIR, 141)), (40101, costume(40101, COSTUME_WEAPON, WEAPON_SWORD as i32)), (19, weapon(19, WEAPON_SWORD)), (1009, weapon(1009, WEAPON_DAGGER))].into(), ..BootTables::default() };
    let mut character = warrior();
    let carried = |id, pos, vnum| PlayerItem { id, window: WINDOW_INVENTORY, pos, vnum, count: 1, ..PlayerItem::default() };
    character.inventory.load(vec![carried(1, 0, 41003), carried(2, 1, 45003), carried(3, 2, 40101), carried(4, 3, 19), carried(5, 4, 1009)], Some(&tables));
    let cell = |cell| ItemPos { window_type: WINDOW_INVENTORY, cell };
    let registry = ItemUseRegistry::standard();
    let bare_body = character.table.parts[0];
    let listed = |character: &PlayerCharacter| (character.table.costume_armor, character.table.costume_hair, character.table.costume_weapon);
    character.table.costume_weapon = 40_192;

    // With empty hands there is nothing a weapon costume could dress: the player is told, nothing moves.
    let refused = character.use_item(&cell(2), Some(&tables), &registry);
    assert_eq!((refused.info_line, refused.saves.len()), (Some("[LS;1220]"), 0));
    assert_eq!(listed(&character), (0, 0, 40_192), "a refused costume is not in the character list");

    let outfit = character.use_item(&cell(0), Some(&tables), &registry);
    assert_eq!((outfit.saves[0].window, outfit.saves[0].pos), (WINDOW_EQUIPMENT, u16::from(equipment::WEAR_COSTUME_BODY)));
    assert!(outfit.appearance_changed);
    character.use_item(&cell(1), Some(&tables), &registry);
    character.use_item(&cell(3), Some(&tables), &registry);
    character.use_item(&cell(2), Some(&tables), &registry);
    assert_eq!(character.table.parts, [41003, 40101, 0, 141, 0], "outfit, sword skin over the sword, the hair number of the hair costume");
    assert_eq!(listed(&character), (41003, 45003, 40101), "the character list gets the item numbers");

    // A dagger takes the sword's place: the skin stays worn but is not shown over another kind of weapon.
    character.use_item(&cell(4), Some(&tables), &registry);
    assert_eq!(character.table.parts[1], 1009);
    // Taking the outfit off shows the character's own body again.
    let outfit_cell = inventory::client_cell((WINDOW_EQUIPMENT, u16::from(equipment::WEAR_COSTUME_BODY)));
    character.use_item(&outfit_cell, Some(&tables), &registry);
    assert_eq!(character.table.parts[0], bare_body);
    assert_eq!(listed(&character).0, 41003, "as in the original, the list keeps the outfit that was taken off");
}

#[test]
fn a_worn_item_gives_its_own_bonuses_and_those_of_its_stones_and_attributes_move_what_they_feed() {
    use hyunasf_protocol::generated::constants::{APPLY_ATT_GRADE_BONUS, APPLY_CON, APPLY_MAX_HP, APPLY_STR, ITEM_METIN, ITEM_WEAPON, WEARABLE_WEAPON};
    use hyunasf_protocol::generated::tables::{ItemApply, ItemTable, PlayerItem, PlayerItemAttribute};
    const SWORD: u32 = 19;
    const ATTACK_STONE: u32 = 28030;
    let sword = ItemTable { vnum: SWORD, size: 2, kind: ITEM_WEAPON as u8, wear_flags: WEARABLE_WEAPON, values: [0, 0, 0, 13, 15, 0], ..ItemTable::default() };
    let mut stone = ItemTable { vnum: ATTACK_STONE, size: 1, kind: ITEM_METIN as u8, wear_flags: WEARABLE_WEAPON, ..ItemTable::default() };
    stone.applies[0] = ItemApply { kind: APPLY_ATT_GRADE_BONUS as u8, value: 10 };
    let tables = BootTables { items: [(SWORD, sword), (ATTACK_STONE, stone)].into(), ..BootTables::default() };
    let attribute = |kind: u32, value| PlayerItemAttribute { kind: kind as u8, value };

    let mut bare = warrior();
    bare.inventory.load(vec![PlayerItem { id: 1, window: WINDOW_EQUIPMENT, pos: u16::from(equipment::WEAR_WEAPON), vnum: SWORD, count: 1, ..PlayerItem::default() }], Some(&tables));
    bare.refresh_parts(Some(&tables));

    let mut blessed = warrior();
    let mut worn = PlayerItem { id: 1, window: WINDOW_EQUIPMENT, pos: u16::from(equipment::WEAR_WEAPON), vnum: SWORD, count: 1, sockets: [ATTACK_STONE as i32, 1, 0, 0, 0, 0], ..PlayerItem::default() };
    worn.attr[0] = attribute(APPLY_MAX_HP, 500);
    worn.attr[1] = attribute(APPLY_STR, 12);
    worn.attr[2] = attribute(APPLY_CON, 5);
    blessed.inventory.load(vec![worn], Some(&tables));
    blessed.refresh_parts(Some(&tables));

    // The health: the plain 500 of the attribute and what five more constitution are worth.
    let per_health = i64::from(blessed.job().initial_points().hit_points_per_health);
    assert_eq!(blessed.max_hit_points(), bare.max_hit_points() + 500 + 5 * per_health);
    // The attack: a warrior gets four thirds per strength, the stone adds its ten.
    let (plain, strong) = (bare.attacker_profile(Some(&tables)).unwrap(), blessed.attacker_profile(Some(&tables)).unwrap());
    assert_eq!(strong.attack_grade, plain.attack_grade + 4 * 12 / 3 + 10);
    // The defense follows the constitution (5 * 100 / 125 with the four the character trained).
    assert_eq!(blessed.defender_profile(Some(&tables)).defense_grade, 1 + (4 + 5) * 100 / 125);
    // The client is shown the sums; the saved table keeps what was trained.
    let points = blessed.points_packet();
    assert_eq!((points.points[POINT_ST], points.points[POINT_HT]), (6 + 12, 4 + 5));
    assert_eq!((blessed.table().st, blessed.table().ht), (6, 4));
}

/// Talismans, gloves and belts protect like the other armor (Owsap); a bracelet has no armor value of its own.
#[test]
fn gloves_talismans_and_belts_count_as_armor() {
    use hyunasf_protocol::generated::constants::{ARMOR_GLOVE, ARMOR_PENDANT, ARMOR_WRIST, ITEM_ARMOR, ITEM_BELT};
    use hyunasf_protocol::generated::tables::{ItemTable, PlayerItem};
    let defense_with = |kind: u32, sub_type: u32| {
        let gear = ItemTable { vnum: 23_089, size: 1, kind: kind as u8, sub_type: sub_type as u8, values: [0, 15, 0, 0, 0, 20], ..ItemTable::default() };
        let tables = BootTables { items: [(gear.vnum, gear)].into(), ..BootTables::default() };
        let mut character = warrior();
        character.inventory.load(vec![PlayerItem { id: 1, window: WINDOW_EQUIPMENT, pos: 0, vnum: 23_089, count: 1, ..PlayerItem::default() }], Some(&tables));
        character.defender_profile(Some(&tables)).defense_grade
    };
    let bare = defense_with(ITEM_ARMOR, ARMOR_WRIST);
    assert_eq!([(ITEM_ARMOR, ARMOR_GLOVE), (ITEM_ARMOR, ARMOR_PENDANT), (ITEM_BELT, 0)].map(|(kind, sub_type)| defense_with(kind, sub_type)), [bare + 15 + 2 * 20; 3]);
}

#[test]
fn the_percent_bonuses_of_items_count_from_the_bare_maximum_and_share_one_limit_with_the_elixirs() {
    use hyunasf_protocol::generated::constants::{APPLY_CON, APPLY_INT, APPLY_MAX_HP, APPLY_MAX_HP_PCT, APPLY_MAX_SP, APPLY_MAX_SP_PCT, ITEM_WEAPON, WEARABLE_WEAPON};
    use hyunasf_protocol::generated::tables::{ItemTable, PlayerItem, PlayerItemAttribute};
    const SWORD: u32 = 19;
    let sword = ItemTable { vnum: SWORD, size: 2, kind: ITEM_WEAPON as u8, wear_flags: WEARABLE_WEAPON, ..ItemTable::default() };
    let tables = BootTables { items: [(SWORD, sword)].into(), ..BootTables::default() };
    let wearing = |character: &mut PlayerCharacter, attributes: &[(u32, i16)]| {
        let mut worn = PlayerItem { id: 1, window: WINDOW_EQUIPMENT, pos: u16::from(equipment::WEAR_WEAPON), vnum: SWORD, count: 1, ..PlayerItem::default() };
        for (slot, (kind, value)) in worn.attr.iter_mut().zip(attributes) {
            *slot = PlayerItemAttribute { kind: *kind as u8, value: *value };
        }
        character.inventory.take((WINDOW_EQUIPMENT, u16::from(equipment::WEAR_WEAPON)));
        character.inventory.load(vec![worn], Some(&tables));
        character.refresh_parts(Some(&tables));
    };
    let maxima = |character: &PlayerCharacter| (character.max_hit_points(), character.max_spell_points());

    let mut character = warrior();
    let (bare_health, bare_spell) = maxima(&character);
    let initial = character.job().initial_points();
    let (per_health, per_intelligence) = (i64::from(initial.hit_points_per_health), i64::from(initial.spell_points_per_intelligence));

    // Neither the plain bonus nor the attribute of the item makes the ten percent bigger.
    wearing(&mut character, &[(APPLY_MAX_HP_PCT, 10), (APPLY_MAX_HP, 500), (APPLY_CON, 5)]);
    assert_eq!(maxima(&character), (bare_health + bare_health / 10 + 500 + 5 * per_health, bare_spell));
    wearing(&mut character, &[(APPLY_MAX_SP_PCT, 10), (APPLY_MAX_SP, 300), (APPLY_INT, 5)]);
    assert_eq!(maxima(&character), (bare_health, bare_spell + bare_spell / 10 + 300 + 5 * per_intelligence));

    // An elixir and an item add up below one limit; the plain bonus is not part of what is limited.
    let mut strong = warrior();
    (strong.table.random_hp, strong.table.random_sp) = (30_000, 10_000);
    let (bare_health, bare_spell) = maxima(&strong);
    wearing(&mut strong, &[(APPLY_MAX_HP_PCT, 10), (APPLY_MAX_SP_PCT, 7), (APPLY_MAX_HP, 500)]);
    assert_eq!(maxima(&strong), (bare_health + bare_health / 10 + 500, bare_spell + bare_spell * 7 / 100), "still below the limits");
    let points = strong.points_packet().points;
    assert_eq!((points[POINT_MAX_HP_PCT], points[POINT_MAX_SP_PCT]), (10, 7), "the client is shown the percent as well");
    strong.add_affect(Affect::plain(crate::affects::AFFECT_QUEST, POINT_MAX_HP_PCT as u8, 10, 300)).unwrap();
    strong.add_affect(Affect::plain(crate::affects::AFFECT_QUEST, POINT_MAX_SP_PCT as u8, 10, 300)).unwrap();
    assert_eq!(maxima(&strong), (bare_health + 3_500 + 500, bare_spell + 800));
}

#[test]
fn the_time_in_the_socket_of_a_costume_is_not_read_as_a_stone() {
    use hyunasf_protocol::generated::constants::{APPLY_MAX_HP, COSTUME_HAIR, ITEM_COSTUME, ITEM_METIN};
    use hyunasf_protocol::generated::tables::{ItemApply, ItemTable, PlayerItem};
    const HAIR: u32 = 45003;
    const STONE: u32 = 28030;
    let hair = ItemTable { vnum: HAIR, size: 1, kind: ITEM_COSTUME as u8, sub_type: COSTUME_HAIR as u8, ..ItemTable::default() };
    let mut stone = ItemTable { vnum: STONE, size: 1, kind: ITEM_METIN as u8, ..ItemTable::default() };
    stone.applies[0] = ItemApply { kind: APPLY_MAX_HP as u8, value: 500 };
    let tables = BootTables { items: [(HAIR, hair), (STONE, stone)].into(), ..BootTables::default() };
    let worn = PlayerItem { id: 1, window: WINDOW_EQUIPMENT, pos: u16::from(equipment::WEAR_COSTUME_HAIR), vnum: HAIR, count: 1, sockets: [STONE as i32, 0, 0, 0, 0, 0], ..PlayerItem::default() };
    assert!(equipment::worn_item_bonuses(&worn, tables.item(HAIR).unwrap(), &tables).is_empty());
}

/// `docs/plans/apply-random.md`: a new serpent weapon rolls its random bonuses, keeps them in the item itself (so
/// they are in the item saved to the db service and come back when it is loaded again), gives them when it is worn,
/// and takes them along to the ground and back.
#[test]
fn a_new_item_rolls_its_random_bonuses_and_gives_them_when_worn() {
    use crate::item_apply_random::{self, ItemApplyRandomTable, RandomApplies, RandomApply};
    use hyunasf_protocol::apply_types::{APPLY_ATTBONUS_STONE, APPLY_RANDOM};
    use hyunasf_protocol::generated::constants::{ITEM_WEAPON, WEARABLE_WEAPON};
    use hyunasf_protocol::generated::tables::{ItemApply, ItemIDRangeTable, ItemTable};
    use hyunasf_protocol::wire::FixedCString;
    const SERPENT_SWORD: u32 = 363;
    let values: Vec<String> = (10..26).map(|value: i32| value.to_string()).collect();
    let random_table = ItemApplyRandomTable::parse(&format!("20\tAPPLY_ATTBONUS_STONE\t1\t{}", values.join("\t"))).unwrap();
    let mut sword = ItemTable { vnum: SERPENT_SWORD, name: FixedCString::from_text("Serpent Sword+3"), size: 2, kind: ITEM_WEAPON as u8, wear_flags: WEARABLE_WEAPON, values: [0, 0, 0, 13, 15, 0], ..ItemTable::default() };
    sword.applies[0] = ItemApply { kind: APPLY_RANDOM as u8, value: 20 };
    let tables = BootTables { items: [(SERPENT_SWORD, sword)].into(), item_apply_random: Arc::new(random_table), ..BootTables::default() };
    let ids = ItemIdAllocator::default();
    ids.set_range(&ItemIDRangeTable { min: 100, max: 200, usable_item_id_min: 100 });
    let mut character = warrior();
    let rolled = RandomApply { kind: APPLY_ATTBONUS_STONE as u8, value: 13, path: 1 };

    let (_, saves) = character.give_new_item(SERPENT_SWORD, 1, crate::item_attributes::NewItemBonuses::Addon, &ids, Some(&tables), &mut fastrand::Rng::with_seed(3)).unwrap();
    let id = saves[0].id;
    let expected: RandomApplies = [rolled, RandomApply::default(), RandomApply::default()];
    assert_eq!(item_apply_random::rolled(&saves[0]), expected, "+3 reads the fourth value; the saved item carries it");
    // Until AR3 / AR4 this pinned the opposite (the roll lived in memory beside the inventory, the item loaded again
    // had none). Since `PlayerItem` carries it and the db service stores it, the same item loaded again (next login,
    // another core) comes back as rolled.
    let mut logged_in_again = warrior();
    logged_in_again.inventory.load(saves.clone(), Some(&tables));
    assert_eq!(item_apply_random::rolled(logged_in_again.inventory.get((WINDOW_INVENTORY, saves[0].pos)).unwrap()), expected);

    let mut worn = character.inventory.take((WINDOW_INVENTORY, saves[0].pos)).unwrap();
    (worn.window, worn.pos) = (WINDOW_EQUIPMENT, u16::from(equipment::WEAR_WEAPON));
    character.inventory.put(worn);
    character.refresh_parts(Some(&tables));
    assert_eq!(character.points_packet().points[POINT_ATTBONUS_STONE], 13);
    assert_eq!(character.attacker_profile(Some(&tables)).unwrap().stone_bonus_percent, 13);

    // To the ground and back: a new item id, the same roll.
    let mut carried = character.inventory.take((WINDOW_EQUIPMENT, u16::from(equipment::WEAR_WEAPON))).unwrap();
    carried.window = WINDOW_INVENTORY;
    let (_, saves) = character.receive_item(carried, &ids, Some(&tables)).unwrap();
    assert_ne!(saves[0].id, id);
    assert_eq!(item_apply_random::rolled(&saves[0])[0], rolled);
}

#[test]
fn the_health_saved_with_the_gear_on_comes_back_when_the_gear_arrives_after_login() {
    use hyunasf_protocol::generated::constants::{APPLY_MAX_HP, ITEM_WEAPON, WEARABLE_WEAPON};
    use hyunasf_protocol::generated::tables::{ItemTable, PlayerItem, PlayerItemAttribute};
    const SWORD: u32 = 19;
    let sword = ItemTable { vnum: SWORD, size: 2, kind: ITEM_WEAPON as u8, wear_flags: WEARABLE_WEAPON, ..ItemTable::default() };
    let tables = BootTables { items: [(SWORD, sword)].into(), ..BootTables::default() };
    let bare_maximum = warrior().max_hit_points();

    // Saved with 400 of the 500 extra points of the sword filled.
    let mut table = warrior().table().clone();
    table.hp = (bare_maximum + 400) as i32;
    let mut character = PlayerCharacter::new(7, table, 1);
    assert_eq!(character.vitals.snapshot().hit_points, bare_maximum, "without the gear the bare maximum is all there is");

    let mut worn = PlayerItem { id: 1, window: WINDOW_EQUIPMENT, pos: u16::from(equipment::WEAR_WEAPON), vnum: SWORD, count: 1, ..PlayerItem::default() };
    worn.attr[0] = PlayerItemAttribute { kind: APPLY_MAX_HP as u8, value: 500 };
    character.inventory.load(vec![worn], Some(&tables));
    character.equipment_loaded(Some(&tables));
    let vitals = character.vitals.snapshot();
    assert_eq!((vitals.hit_points, vitals.max_hit_points), (bare_maximum + 400, bare_maximum + 500));
}

/// Three hair costumes: +10% of both maxima, +200 health, and one that gives nothing; the third attribute set is
/// constitution and intelligence. All go into the same cell.
const PERCENT_HAIR: u32 = 45146;
const HEALTH_HAIR: u32 = 45147;
const PLAIN_HAIR: u32 = 45148;
const ATTRIBUTE_HAIR: u32 = 45149;

fn hair_tables() -> BootTables {
    use hyunasf_protocol::generated::constants::{APPLY_CON, APPLY_INT, APPLY_MAX_HP, APPLY_MAX_HP_PCT, APPLY_MAX_SP_PCT, COSTUME_HAIR, ITEM_COSTUME};
    use hyunasf_protocol::generated::tables::{ItemApply, ItemTable};
    let hair = |vnum, applies: &[(u32, i32)]| {
        let mut proto = ItemTable { vnum, size: 1, kind: ITEM_COSTUME as u8, sub_type: COSTUME_HAIR as u8, ..ItemTable::default() };
        for (slot, (kind, value)) in proto.applies.iter_mut().zip(applies) {
            *slot = ItemApply { kind: *kind as u8, value: *value };
        }
        (vnum, proto)
    };
    BootTables { items: [hair(PERCENT_HAIR, &[(APPLY_MAX_HP_PCT, 10), (APPLY_MAX_SP_PCT, 10)]), hair(HEALTH_HAIR, &[(APPLY_MAX_HP, 200)]), hair(PLAIN_HAIR, &[]), hair(ATTRIBUTE_HAIR, &[(APPLY_CON, 5), (APPLY_INT, 5)])].into(), ..BootTables::default() }
}

/// A warrior that carries `vnums` in the first cells.
fn carrying(vnums: &[u32], tables: &BootTables) -> PlayerCharacter {
    use hyunasf_protocol::generated::tables::PlayerItem;
    let mut character = warrior();
    let items = vnums.iter().enumerate().map(|(cell, vnum)| PlayerItem { id: cell as u32 + 1, window: WINDOW_INVENTORY, pos: cell as u16, vnum: *vnum, count: 1, ..PlayerItem::default() }).collect();
    character.inventory.load(items, Some(tables));
    character
}

fn use_slot(character: &mut PlayerCharacter, slot: Slot, tables: &BootTables) -> ItemChange {
    character.use_item(&inventory::client_cell(slot), Some(tables), &ItemUseRegistry::standard())
}

const WORN_HAIR: Slot = (WINDOW_EQUIPMENT, equipment::WEAR_COSTUME_HAIR as u16);

#[test]
fn health_and_spell_points_move_in_proportion_with_what_an_item_gives_to_their_maxima() {
    let tables = hair_tables();
    let mut character = carrying(&[PERCENT_HAIR], &tables);
    let (bare_health, bare_spell) = (character.max_hit_points(), character.max_spell_points());

    // Full stays full, on and off.
    character.table.sp = bare_spell as i32;
    use_slot(&mut character, (WINDOW_INVENTORY, 0), &tables);
    assert_eq!((character.vitals.snapshot().hit_points, i64::from(character.table.sp)), (bare_health * 110 / 100, bare_spell * 110 / 100));
    use_slot(&mut character, WORN_HAIR, &tables);
    assert_eq!((character.vitals.snapshot().hit_points, i64::from(character.table.sp)), (bare_health, bare_spell));

    // Half stays half; whoever has a single point left keeps it.
    character.vitals.take_damage(bare_health / 2);
    character.table.sp = 100;
    let carried = character.inventory.slots_of(PERCENT_HAIR)[0];
    use_slot(&mut character, carried, &tables);
    assert_eq!((character.vitals.snapshot().hit_points, character.table.sp), (bare_health / 2 * 110 / 100, 110));
    character.vitals.take_damage(character.vitals.snapshot().hit_points - 1);
    use_slot(&mut character, WORN_HAIR, &tables);
    assert_eq!(character.vitals.snapshot().hit_points, 1);
}

#[test]
fn constitution_intelligence_and_effects_move_the_maxima_only() {
    let tables = hair_tables();
    let mut character = carrying(&[ATTRIBUTE_HAIR], &tables);
    character.table.sp = 100;
    let health = character.vitals.snapshot().hit_points;
    use_slot(&mut character, (WINDOW_INVENTORY, 0), &tables);
    assert!(character.max_hit_points() > health);
    assert_eq!((character.vitals.snapshot().hit_points, character.table.sp), (health, 100));
    character.add_affect(Affect::plain(crate::affects::AFFECT_QUEST, POINT_MAX_HP_PCT as u8, 10, 300)).unwrap();
    assert_eq!(character.vitals.snapshot().hit_points, health);
}

#[test]
fn a_dead_character_gets_no_health_from_an_item() {
    let tables = hair_tables();
    let mut character = carrying(&[PERCENT_HAIR], &tables);
    character.table.sp = 100;
    character.vitals.take_damage(1_000_000);
    let mut hair = character.inventory.take((WINDOW_INVENTORY, 0)).unwrap();
    (hair.window, hair.pos) = WORN_HAIR;
    character.inventory.put(hair);
    character.refresh_parts(Some(&tables));
    assert_eq!((character.vitals.snapshot().hit_points, character.table.sp), (0, 100));
    assert!(character.vitals.is_dead());
}

#[test]
fn swapping_an_item_for_one_without_bonuses_tells_the_client_the_smaller_numbers() {
    let tables = hair_tables();
    let mut character = carrying(&[HEALTH_HAIR, PLAIN_HAIR], &tables);
    let bare = character.max_hit_points();
    use_slot(&mut character, (WINDOW_INVENTORY, 0), &tables);
    assert_eq!(character.vitals.snapshot().hit_points, bare + 200);
    let swapped = use_slot(&mut character, (WINDOW_INVENTORY, 1), &tables);
    assert_eq!(character.vitals.snapshot().hit_points, bare);
    assert!(swapped.packets.contains(&character.points_packet().to_wire_bytes()), "the client hears of it");
}

#[test]
fn wearing_an_item_with_strength_tells_the_client_the_new_strength() {
    use hyunasf_protocol::generated::constants::{APPLY_STR, ARMOR_WRIST, ITEM_ARMOR, WEARABLE_WRIST};
    use hyunasf_protocol::generated::game_to_client::Points;
    use hyunasf_protocol::generated::tables::{ItemTable, PlayerItem, PlayerItemAttribute};
    const BRACELET: u32 = 14009;
    let bracelet = ItemTable { vnum: BRACELET, size: 1, kind: ITEM_ARMOR as u8, sub_type: ARMOR_WRIST as u8, wear_flags: WEARABLE_WRIST, ..ItemTable::default() };
    let tables = BootTables { items: [(BRACELET, bracelet)].into(), ..BootTables::default() };
    let mut character = warrior();
    let mut carried = PlayerItem { id: 1, window: WINDOW_INVENTORY, pos: 4, vnum: BRACELET, count: 1, ..PlayerItem::default() };
    carried.attr[0] = PlayerItemAttribute { kind: APPLY_STR as u8, value: 10 };
    character.inventory.load(vec![carried], Some(&tables));

    let change = character.use_item(&ItemPos { window_type: WINDOW_INVENTORY, cell: 4 }, Some(&tables), &ItemUseRegistry::standard());
    let points = change.packets.iter().filter(|packet| packet[0] == game_to_client::CHARACTER_POINTS).find_map(|packet| Points::decode(&mut &packet[..]).ok()).expect("the points are sent again");
    assert_eq!(points.points[POINT_ST], 6 + 10);
}

#[test]
fn a_special_page_takes_only_its_own_kind_of_item_however_the_item_gets_there() {
    use hyunasf_protocol::generated::constants::{ITEM_ARMOR, ITEM_FLAG_STACKABLE, ITEM_METIN, ITEM_SKILLBOOK, METIN_NORMAL, WEARABLE_BODY};
    use hyunasf_protocol::generated::tables::{ItemIDRangeTable, ItemTable, PlayerItem};
    const BOOK: u32 = 50300;
    const STONE: u32 = 28030;
    const ARMOR: u32 = 11200;
    let book = ItemTable { vnum: BOOK, kind: ITEM_SKILLBOOK as u8, size: 1, ..ItemTable::default() };
    let stone = ItemTable { vnum: STONE, kind: ITEM_METIN as u8, sub_type: METIN_NORMAL as u8, size: 1, flags: ITEM_FLAG_STACKABLE, ..ItemTable::default() };
    let armor = ItemTable { vnum: ARMOR, kind: ITEM_ARMOR as u8, wear_flags: WEARABLE_BODY, size: 1, ..ItemTable::default() };
    let tables = BootTables { items: [(BOOK, book), (STONE, stone), (ARMOR, armor)].into(), ..BootTables::default() };
    let mut character = warrior();
    let carried = |id, pos, vnum, count| PlayerItem { id, window: WINDOW_INVENTORY, pos, vnum, count, ..PlayerItem::default() };
    character.inventory.load(
        vec![carried(1, 0, BOOK, 1), carried(2, 1, STONE, 5), carried(3, 2, ARMOR, 1), PlayerItem { id: 4, window: WINDOW_EQUIPMENT, pos: 0, vnum: ARMOR, count: 1, ..PlayerItem::default() }],
        Some(&tables),
    );
    let cell = |cell| ItemPos { window_type: WINDOW_INVENTORY, cell };
    let ids = ItemIdAllocator::default();
    ids.set_range(&ItemIDRangeTable { min: 500, max: 501, usable_item_id_min: 500 });
    const BOOK_CELL: u16 = 180;
    const STONE_CELL: u16 = 360;
    let is_refused = |change: ItemChange| change.saves.is_empty() && change.packets.is_empty();

    // Onto a free cell: only the right kind.
    assert!(is_refused(character.move_item(&cell(0), &cell(STONE_CELL), 0, &ids, Some(&tables))), "a book on the stones' pages");
    assert!(is_refused(character.move_item(&cell(2), &cell(BOOK_CELL), 0, &ids, Some(&tables))), "an armor on the books' pages");
    assert_eq!(character.move_item(&cell(0), &cell(BOOK_CELL), 0, &ids, Some(&tables)).saves[0].pos, BOOK_CELL);
    // A part of a stack is held to the same rule as the whole of it.
    assert!(is_refused(character.move_item(&cell(1), &cell(BOOK_CELL + 1), 2, &ids, Some(&tables))), "stones split onto the books' pages");
    assert_eq!(character.move_item(&cell(1), &cell(STONE_CELL), 2, &ids, Some(&tables)).saves.len(), 2);
    // A swap needs both items to be allowed where the other one was.
    assert!(is_refused(character.move_item(&cell(2), &cell(BOOK_CELL), 0, &ids, Some(&tables))), "an armor swapped with a book on the books' pages");
    assert!(is_refused(character.move_item(&cell(BOOK_CELL), &cell(STONE_CELL), 0, &ids, Some(&tables))), "a book swapped with stones on the stones' pages");
    // A worn item does not come off straight onto a special page.
    assert!(is_refused(character.move_item(&ItemPos { window_type: WINDOW_INVENTORY, cell: 1080 }, &cell(BOOK_CELL + 1), 0, &ids, Some(&tables))));
    // Back onto the normal pages everything may go.
    assert_eq!(character.move_item(&cell(BOOK_CELL), &cell(10), 0, &ids, Some(&tables)).saves[0].pos, 10);
}

#[test]
fn an_item_that_arrives_goes_to_the_special_pages_of_its_kind() {
    use hyunasf_protocol::generated::constants::{ITEM_FLAG_STACKABLE, ITEM_GIFTBOX, ITEM_METIN, ITEM_SKILLBOOK, METIN_NORMAL};
    use hyunasf_protocol::generated::tables::{ItemIDRangeTable, ItemTable, PlayerItem};
    const BOOK: u32 = 50300;
    const STONE: u32 = 28030;
    const CHEST: u32 = 50006;
    const POTION: u32 = 27001;
    let book = ItemTable { vnum: BOOK, kind: ITEM_SKILLBOOK as u8, size: 1, ..ItemTable::default() };
    let stone = ItemTable { vnum: STONE, kind: ITEM_METIN as u8, sub_type: METIN_NORMAL as u8, size: 1, flags: ITEM_FLAG_STACKABLE, ..ItemTable::default() };
    let chest = ItemTable { vnum: CHEST, kind: ITEM_GIFTBOX as u8, size: 1, ..ItemTable::default() };
    let potion = ItemTable { vnum: POTION, size: 1, flags: ITEM_FLAG_STACKABLE, ..ItemTable::default() };
    let tables = BootTables { items: [(BOOK, book), (STONE, stone), (CHEST, chest), (POTION, potion)].into(), ..BootTables::default() };
    let ids = ItemIdAllocator::default();
    ids.set_range(&ItemIDRangeTable { min: 500, max: 1500, usable_item_id_min: 500 });
    let mut character = warrior();
    // An old stack of stones still lies on the normal pages, where it was put before the pages were sorted.
    character.inventory.load(vec![PlayerItem { id: 1, window: WINDOW_INVENTORY, pos: 4, vnum: STONE, count: 3, ..PlayerItem::default() }], Some(&tables));
    let received_at = |character: &mut PlayerCharacter, vnum: u32, count: u32| character.give_new_item(vnum, count, crate::item_attributes::NewItemBonuses::Addon, &ids, Some(&tables), &mut fastrand::Rng::with_seed(1)).map(|(_, saves)| (saves[0].pos, saves[0].count));

    // Whatever brings it (a pickup, a purchase, a quest), the item lands on the first free cell of its kind.
    assert_eq!(received_at(&mut character, BOOK, 1), Ok((180, 1)));
    assert_eq!(received_at(&mut character, BOOK, 1), Ok((181, 1)));
    assert_eq!(received_at(&mut character, CHEST, 1), Ok((720, 1)));
    assert_eq!(received_at(&mut character, POTION, 5), Ok((0, 5)), "an item of no special kind takes the normal pages");
    // A stack with room takes its like wherever it lies; a stack of its own starts on the stones' pages.
    assert_eq!(received_at(&mut character, STONE, 2), Ok((4, 5)));
    character.inventory.take((WINDOW_INVENTORY, 4));
    assert_eq!(received_at(&mut character, STONE, 2), Ok((360, 2)));
    // With the books' pages full a book has no room, however empty the normal pages are (like the original).
    for _ in 182..360 {
        received_at(&mut character, BOOK, 1).unwrap();
    }
    assert_eq!(received_at(&mut character, BOOK, 1), Err("Not enough inventory space."));
}

#[test]
fn the_jewels_of_a_worn_bracelet_wear_and_the_carried_one_keeps_its_time() {
    use hyunasf_protocol::generated::constants::{APPLY_MAX_HP, ARMOR_WRIST, ITEM_ARMOR};
    use hyunasf_protocol::generated::tables::{ItemApply, ItemTable, PlayerItem};
    const BRACELET: u32 = 14000;
    let mut bracelet = ItemTable { vnum: BRACELET, size: 1, kind: ITEM_ARMOR as u8, sub_type: ARMOR_WRIST as u8, ..ItemTable::default() };
    bracelet.applies[0] = ItemApply { kind: APPLY_MAX_HP as u8, value: 100 };
    let tables = BootTables { items: [(BRACELET, bracelet)].into(), ..BootTables::default() };
    let mut character = warrior();
    let worn = PlayerItem { id: 1, window: WINDOW_EQUIPMENT, pos: u16::from(equipment::WEAR_WRIST), vnum: BRACELET, count: 1, sockets: [1, 1, 100, 0, 0, 0], ..PlayerItem::default() };
    let carried = PlayerItem { id: 2, window: WINDOW_INVENTORY, pos: 0, vnum: BRACELET, count: 1, sockets: [1, 1, 100, 0, 0, 0], ..PlayerItem::default() };
    character.inventory.load(vec![worn, carried], Some(&tables));
    character.refresh_parts(Some(&tables));
    let with_jewel = character.max_hit_points();

    let first = character.wear_down_accessories(60, &tables);
    assert_eq!(first.saves.iter().map(|item| (item.id, item.sockets[2])).collect::<Vec<_>>(), vec![(1, 40)]);
    assert_eq!(character.max_hit_points(), with_jewel, "the bonus stays while the jewel is in");

    let second = character.wear_down_accessories(60, &tables);
    assert_eq!(second.saves[0].sockets[..3], [0, 1, 0]);
    assert_eq!(character.max_hit_points(), with_jewel - 10, "the jewel's 10% is gone");
    assert!(!second.packets.is_empty());
    let third = character.wear_down_accessories(60, &tables);
    assert!(third.saves.is_empty(), "no jewel left, nothing wears");
    assert_eq!(character.inventory.get((WINDOW_INVENTORY, 0)).map(|item| item.sockets[2]), Some(100));
}

const MOUNT_CELL: Slot = (WINDOW_EQUIPMENT, equipment::WEAR_COSTUME_MOUNT as u16);

/// Two mounts (items 71124 and 52001: the white lion 20114 with 30% experience, the boar 20201 with 30 speed), a level
/// 50 mount, a body armor and a tuxedo.
fn mount_tables() -> BootTables {
    use hyunasf_protocol::generated::constants::{APPLY_MALL_EXPBONUS, APPLY_MOUNT, APPLY_MOV_SPEED, COSTUME_MOUNT, ITEM_ARMOR, ITEM_COSTUME, LIMIT_LEVEL, WEARABLE_BODY};
    use hyunasf_protocol::generated::tables::{ItemApply, ItemLimit, ItemTable};
    let mount = |vnum: u32, animal: i32, kind: u32, value: i32| ItemTable { vnum, size: 1, kind: ITEM_COSTUME as u8, sub_type: COSTUME_MOUNT as u8, applies: [ItemApply { kind: APPLY_MOUNT as u8, value: animal }, ItemApply { kind: kind as u8, value }, ItemApply::default()], ..ItemTable::default() };
    let body = |vnum: u32| ItemTable { vnum, size: 2, kind: ITEM_ARMOR as u8, wear_flags: WEARABLE_BODY, ..ItemTable::default() };
    let for_level_50 = ItemTable { limits: [ItemLimit { kind: LIMIT_LEVEL as u8, value: 50 }, ItemLimit::default()], ..mount(52_011, 20_209, APPLY_MOV_SPEED, 50) };
    let items = [mount(71_124, 20_114, APPLY_MALL_EXPBONUS, 30), mount(52_001, 20_201, APPLY_MOV_SPEED, 30), for_level_50, body(11_200), body(11_901)];
    BootTables { items: items.into_iter().map(|item| (item.vnum, item)).collect(), ..BootTables::default() }
}

/// The warrior with these items, from cell 0 on.
fn rider_with(items: &[u32], tables: &BootTables) -> PlayerCharacter {
    let mut character = warrior();
    let carried = items.iter().enumerate().map(|(cell, vnum)| PlayerItem { id: cell as u32 + 1, window: WINDOW_INVENTORY, pos: cell as u16, vnum: *vnum, count: 1, ..PlayerItem::default() });
    character.inventory.load(carried.collect(), Some(tables));
    character
}

#[test]
fn a_worn_mount_is_ridden_until_its_rider_gets_off() {
    let tables = mount_tables();
    let mut character = rider_with(&[52_001], &tables);
    // The item chosen at the creation of the character is not a mount it rides.
    character.table.mount_vnum = 71_300;
    assert_eq!((character.update_packet().mount_vnum, character.additional_info_packet().mount_vnum), (0, 0));

    let change = character.ride_carried_mount(Some(&tables)).unwrap();
    assert_eq!((change.saves[0].window, change.saves[0].pos), MOUNT_CELL);
    assert_eq!((character.update_packet().mount_vnum, character.additional_info_packet().mount_vnum), (20_201, 20_201));
    assert_eq!(character.points_packet().points[POINT_MOV_SPEED], 130);
    assert_eq!(character.points_packet().points[POINT_MOUNT], 20_201);
    // The client reads the mount only when a character appears: an update would leave the rider on foot.
    assert!(change.appearance_changed && change.mount_changed);
    assert!(change.packets.contains(&character.appearance_packets()));

    let change = character.dismount(Some(&tables));
    assert!(change.mount_changed);
    assert!(change.packets.contains(&character.appearance_packets()));
    assert!(!character.is_riding());
    assert_eq!(character.points_packet().points[POINT_MOV_SPEED], 100);
    assert_eq!((character.table.mount_vnum, character.dismount(Some(&tables)).packets.len()), (71_300, 0), "on foot there is nothing to get off");
}

#[test]
fn a_mount_stays_worn_beside_its_owner_and_is_ridden_again() {
    let tables = mount_tables();
    // Another mount lies in the inventory: the one that is there already comes first.
    let mut character = rider_with(&[52_001, 71_124], &tables);
    character.ride_mount(Some(&tables)).unwrap();
    assert_eq!(character.walking_mount_vnum(Some(&tables)), None);

    let change = character.dismount(Some(&tables));
    assert_eq!((change.saves[0].window, change.saves[0].pos), MOUNT_CELL);
    assert!(mounts::walks_beside(&change.saves[0]), "the saved item remembers it for the next login");
    assert_eq!(character.walking_mount_vnum(Some(&tables)), Some(20_201));
    assert_eq!(character.points_packet().points[POINT_MOUNT], 0);

    // The same after a login.
    character.equipment_loaded(Some(&tables));
    assert!(!character.is_riding());

    let change = character.ride_mount(Some(&tables)).unwrap();
    assert!(change.mount_changed && !mounts::walks_beside(&change.saves[0]));
    assert_eq!((character.mount_vnum(), character.walking_mount_vnum(Some(&tables))), (20_201, None));
    assert_eq!(character.points_packet().points[POINT_MOV_SPEED], 130);
}

#[test]
fn a_mount_that_leaves_its_cell_no_longer_walks_beside_anybody() {
    let tables = mount_tables();
    let mut character = rider_with(&[52_001, 71_124], &tables);
    character.ride_mount(Some(&tables)).unwrap();
    character.dismount(Some(&tables));
    // Another mount takes its place and is ridden at once.
    let second = ItemPos { window_type: WINDOW_INVENTORY, cell: 1 };
    let change = character.use_item(&second, Some(&tables), &ItemUseRegistry::standard());
    assert!(change.saves.iter().all(|item| !mounts::walks_beside(item)));
    assert_eq!((character.mount_vnum(), character.walking_mount_vnum(Some(&tables))), (20_114, None));

    character.dismount(Some(&tables));
    let worn = ItemPos { window_type: WINDOW_INVENTORY, cell: inventory::INVENTORY_CELL_COUNT + MOUNT_CELL.1 };
    let change = character.use_item(&worn, Some(&tables), &ItemUseRegistry::standard());
    assert_eq!((change.saves[0].window, mounts::walks_beside(&change.saves[0])), (WINDOW_INVENTORY, false));
    assert_eq!(character.walking_mount_vnum(Some(&tables)), None);
}

#[test]
fn a_rider_that_changes_mounts_is_on_foot_in_between() {
    let tables = mount_tables();
    let mut character = rider_with(&[52_001, 71_124], &tables);
    character.ride_carried_mount(Some(&tables)).unwrap();
    let change = character.use_item(&ItemPos { window_type: WINDOW_INVENTORY, cell: 1 }, Some(&tables), &ItemUseRegistry::standard());
    assert_eq!(character.mount_vnum(), 20_114);
    // What the players in sight see on the way: the whole character again, with no mount.
    let info_at = <CharacterAdd as WireCodec>::WIRE_SIZE;
    let on_foot = CharacterAdditionalInfo::decode(&mut &change.intermediate_looks[0][info_at..]).unwrap();
    assert_eq!((change.intermediate_looks.len(), on_foot.mount_vnum), (1, 0));
    assert!(change.packets.contains(&change.intermediate_looks[0]) && change.packets.contains(&character.appearance_packets()));
}

#[test]
fn changing_clothes_on_a_mount_is_a_plain_update_and_wedding_clothes_are_refused() {
    let tables = mount_tables();
    let mut character = rider_with(&[52_001, 11_200, 11_901], &tables);
    let (armor, tuxedo) = (ItemPos { window_type: WINDOW_INVENTORY, cell: 1 }, ItemPos { window_type: WINDOW_INVENTORY, cell: 2 });
    character.ride_carried_mount(Some(&tables)).unwrap();
    let change = character.use_item(&armor, Some(&tables), &ItemUseRegistry::standard());
    assert!(change.appearance_changed && !change.mount_changed);
    let refused = character.use_item(&tuxedo, Some(&tables), &ItemUseRegistry::standard());
    assert_eq!((refused.info_line, refused.saves.len()), (Some("[LS;883]"), 0));
    character.dismount(Some(&tables));
    assert_eq!(character.use_item(&tuxedo, Some(&tables), &ItemUseRegistry::standard()).info_line, None, "on foot they are fine");
}

#[test]
fn getting_off_a_mount_needs_no_room_in_the_inventory() {
    let tables = mount_tables();
    let mut character = rider_with(&[52_001], &tables);
    character.ride_carried_mount(Some(&tables)).unwrap();
    let mut id = 100;
    while let Some(cell) = character.inventory.first_free_cell(1, &[], Some(&tables)) {
        character.inventory.put(PlayerItem { id, window: WINDOW_INVENTORY, pos: cell, vnum: 71_124, count: 1, ..PlayerItem::default() });
        id += 1;
    }
    let change = character.dismount(Some(&tables));
    assert_eq!((change.info_line, character.is_riding()), (None, false));
}

#[test]
fn only_the_owner_of_a_military_horse_uses_skills_on_a_mount() {
    let tables = mount_tables();
    let mut character = rider_with(&[52_001], &tables);
    character.table.skills[1].level = 5;
    assert!(character.may_use_skill(1));
    character.ride_carried_mount(Some(&tables)).unwrap();
    assert!(!character.may_use_skill(1));
    character.table.horse.level = 21;
    assert!(character.may_use_skill(1));
}

#[test]
fn the_white_lion_and_its_item_both_add_experience() {
    let tables = mount_tables();
    let mut character = rider_with(&[71_124], &tables);
    character.set_level(60);
    assert_eq!(character.experience_from_kill(1_000, 60), 1_000);
    character.ride_carried_mount(Some(&tables)).unwrap();
    assert_eq!(character.experience_from_kill(1_000, 60), 1_600, "30 percent of the animal, 30 percent of the item");
}

#[test]
fn the_first_carried_mount_decides_even_when_it_is_refused() {
    let tables = mount_tables();
    let mut character = rider_with(&[52_011, 52_001], &tables);
    assert_eq!(character.ride_carried_mount(Some(&tables)).unwrap().info_line, Some("[LS;462]"), "the level is too low");
    assert!(!character.is_riding());
    assert!(warrior().ride_carried_mount(Some(&tables)).is_none(), "nothing to ride");
}

#[test]
fn an_attribute_bonus_tells_the_client_everything_that_follows_from_it() {
    let mut character = warrior();
    let before = character.points_packet().points;
    for (point, moved) in [(POINT_ST, POINT_ATT_GRADE), (POINT_HT, POINT_MAX_HP), (POINT_IQ, POINT_MAX_SP), (POINT_MAX_HP_PCT, POINT_MAX_HP), (POINT_MAX_SP_PCT, POINT_MAX_SP), (POINT_ATTBONUS_ANIMAL, POINT_ATTBONUS_ANIMAL)] {
        let packets = character.add_affect(Affect::plain(crate::affects::AFFECT_QUEST, point as u8, 5, 300)).expect("nothing of the kind runs");
        let after = character.points_packet().points;
        assert!(after[moved] > before[moved], "point {moved} follows point {point}");
        for expected in [point, moved] {
            assert!(packets.contains(&character.point_change(expected, 0, after[expected])), "the client hears of point {expected}");
        }
    }
    assert!(character.add_affect(Affect::plain(crate::affects::AFFECT_QUEST, POINT_ST as u8, 5, 300)).is_none(), "one bonus per point");
}

#[test]
fn a_regeneration_bonus_makes_the_natural_recovery_bigger() {
    let mut character = warrior();
    character.vitals.take_damage(500);
    let before = character.vitals.snapshot();
    let plain = 15 + before.max_hit_points / 100;
    assert_eq!(character.recover_hit_points(Activity::Moving), Some(character.hit_points_change_packet(plain, before.hit_points + plain)));
    character.add_affect(Affect::plain(crate::affects::AFFECT_QUEST, POINT_HP_REGEN as u8, 50, 300));
    character.recover_hit_points(Activity::Moving);
    assert_eq!(character.vitals.snapshot().hit_points, before.hit_points + plain + plain + plain / 2);
}

#[test]
fn hit_points_stop_at_the_maximum_and_do_not_raise_the_dead() {
    let character = warrior();
    character.vitals.recover(i64::MAX);
    assert_eq!(character.recover_hit_points(Activity::Resting), None, "nothing is missing");
    character.vitals.take_damage(1);
    let maximum = character.vitals.snapshot().max_hit_points;
    assert_eq!(character.recover_hit_points(Activity::Resting), Some(character.hit_points_change_packet(1, maximum)));
    character.vitals.take_damage(i64::MAX);
    assert_eq!(character.recover_hit_points(Activity::Resting), None);
}

#[test]
fn the_bonuses_of_a_weapon_reach_the_hit_and_the_defense() {
    use hyunasf_protocol::generated::constants::{APPLY_CRITICAL_PCT, APPLY_IMMUNE_STUN, APPLY_RESIST_DAGGER, APPLY_RESIST_MAGIC, APPLY_STEAL_HP, APPLY_STEAL_SP, APPLY_STUN_PCT, ITEM_WEAPON, WEAPON_TWO_HANDED, WEARABLE_WEAPON};
    use hyunasf_protocol::generated::tables::{ItemTable, PlayerItem, PlayerItemAttribute};
    const SPEAR: u32 = 3_000;
    let spear = ItemTable { vnum: SPEAR, size: 2, kind: ITEM_WEAPON as u8, sub_type: WEAPON_TWO_HANDED as u8, wear_flags: WEARABLE_WEAPON, ..ItemTable::default() };
    let tables = BootTables { items: [(SPEAR, spear)].into(), ..BootTables::default() };
    let mut worn = PlayerItem { id: 1, window: WINDOW_EQUIPMENT, pos: u16::from(equipment::WEAR_WEAPON), vnum: SPEAR, count: 1, ..PlayerItem::default() };
    let attributes = [(APPLY_STUN_PCT, 8), (APPLY_STEAL_HP, 9), (APPLY_STEAL_SP, 10), (APPLY_RESIST_DAGGER, 11), (APPLY_RESIST_MAGIC, 12), (APPLY_IMMUNE_STUN, 1), (APPLY_CRITICAL_PCT, 13)];
    for (slot, (kind, value)) in worn.attr.iter_mut().zip(attributes) {
        *slot = PlayerItemAttribute { kind: kind as u8, value };
    }
    let mut character = warrior();
    character.inventory.load(vec![worn], Some(&tables));
    character.refresh_parts(Some(&tables));

    let attacker = character.attacker_profile(Some(&tables)).unwrap();
    assert_eq!(attacker.weapon_sub_type, Some(WEAPON_TWO_HANDED as u8));
    assert_eq!((attacker.stun_percent, attacker.steal_hit_points_percent, attacker.steal_spell_points_percent), (8, 9, 10));
    let defender = character.defender_profile(Some(&tables));
    assert_eq!((defender.weapon_resists.dagger, defender.magic_resist_percent, defender.is_stun_immune), (11, 12, true));
    assert_eq!(character.skill_caster(1, Some(&tables)).critical_percent, 13);
}

#[test]
fn what_a_hit_gives_back_fills_the_points() {
    let mut character = warrior();
    character.vitals.take_damage(100);
    let before = character.vitals.snapshot().hit_points;
    assert_eq!(character.take_hit_gain(HitGain::HitPoints(12)).len(), 1);
    assert_eq!(character.vitals.snapshot().hit_points, before + 12);
    character.table.sp = 10;
    character.take_hit_gain(HitGain::SpellPoints(5));
    assert_eq!(character.table.sp, 15);
}

#[test]
fn one_kill_in_ten_gives_a_share_of_the_maximum_back() {
    use hyunasf_protocol::generated::constants::APPLY_KILL_HP_RECOVER;
    use hyunasf_protocol::generated::tables::{ItemTable, PlayerItem, PlayerItemAttribute};
    let tables = BootTables { items: [(19, ItemTable { vnum: 19, ..ItemTable::default() })].into(), ..BootTables::default() };
    let mut worn = PlayerItem { id: 1, window: WINDOW_EQUIPMENT, pos: u16::from(equipment::WEAR_WEAPON), vnum: 19, count: 1, ..PlayerItem::default() };
    worn.attr[0] = PlayerItemAttribute { kind: APPLY_KILL_HP_RECOVER as u8, value: 10 };
    let mut character = warrior();
    let mut random = fastrand::Rng::with_seed(1);
    assert!((0..100).all(|_| character.roll_kill_recovery(&mut random).is_empty()), "nothing worn, nothing given");
    character.inventory.load(vec![worn], Some(&tables));
    character.refresh_parts(Some(&tables));
    let share = HitGain::HitPoints((character.max_hit_points() / 10) as i32);
    let given = (0..1_000).filter(|_| character.roll_kill_recovery(&mut random) == [share]).count();
    assert!((70..=130).contains(&given), "{given} of 1000");
}

#[test]
fn the_ailment_bonuses_of_a_weapon_reach_the_hit_and_the_defense() {
    use hyunasf_protocol::generated::constants::{APPLY_BLEEDING_PCT, APPLY_IMMUNE_SLOW, APPLY_POISON_PCT, APPLY_SLOW_PCT, ITEM_WEAPON};
    use hyunasf_protocol::generated::tables::{ItemTable, PlayerItem, PlayerItemAttribute};
    let tables = BootTables { items: [(19, ItemTable { vnum: 19, kind: ITEM_WEAPON as u8, ..ItemTable::default() })].into(), ..BootTables::default() };
    let mut worn = PlayerItem { id: 1, window: WINDOW_EQUIPMENT, pos: u16::from(equipment::WEAR_WEAPON), vnum: 19, count: 1, ..PlayerItem::default() };
    for (slot, (kind, value)) in worn.attr.iter_mut().zip([(APPLY_SLOW_PCT, 8), (APPLY_POISON_PCT, 7), (APPLY_BLEEDING_PCT, 6), (APPLY_IMMUNE_SLOW, 1)]) {
        *slot = PlayerItemAttribute { kind: kind as u8, value };
    }
    let mut character = warrior();
    character.table.level = 42;
    character.inventory.load(vec![worn], Some(&tables));
    character.refresh_parts(Some(&tables));
    let attacker = character.attacker_profile(Some(&tables)).unwrap();
    assert_eq!((attacker.slow_percent, attacker.poison_percent, attacker.bleeding_percent), (8, 7, 6));
    let defender = character.defender_profile(Some(&tables));
    assert_eq!((defender.level, defender.is_slow_immune), (42, true));
}

const BOW: u32 = 2000;
const ARROW: u32 = 8000;
const QUIVER: u32 = 79501;
const DAGGER: u32 = 1000;

fn archery_tables() -> BootTables {
    use hyunasf_protocol::generated::constants::{ITEM_WEAPON, LIMIT_REAL_TIME, WEAPON_ARROW, WEAPON_BOW, WEAPON_DAGGER, WEAPON_QUIVER};
    use hyunasf_protocol::generated::tables::{ItemLimit, ItemTable};
    let weapon = |vnum: u32, sub_type: u32, values: [i32; 6]| (vnum, ItemTable { vnum, size: 1, kind: ITEM_WEAPON as u8, sub_type: sub_type as u8, values, ..ItemTable::default() });
    let mut quiver = weapon(QUIVER, WEAPON_QUIVER, [0, 4, 0, 25, 0, 0]);
    quiver.1.limits[0] = ItemLimit { kind: LIMIT_REAL_TIME as u8, value: 86_400 };
    BootTables { items: [weapon(BOW, WEAPON_BOW, [0, 0, 0, 7, 29, 8]), weapon(ARROW, WEAPON_ARROW, [0, 1, 0, 3, 0, 0]), weapon(DAGGER, WEAPON_DAGGER, [0, 0, 0, 5, 9, 0]), quiver].into(), ..BootTables::default() }
}

/// An assassin (the warrior of the other tests with another job) that wears these items.
fn assassin_with(weapon: Option<u32>, arrows: Option<PlayerItem>, tables: &BootTables) -> PlayerCharacter {
    let mut character = PlayerCharacter::new(7, PlayerTable { job: 1, ..warrior().table().clone() }, 1);
    let weapon = weapon.map(|vnum| PlayerItem { id: 1, window: WINDOW_EQUIPMENT, pos: u16::from(equipment::WEAR_WEAPON), vnum, count: 1, ..PlayerItem::default() });
    let arrows = arrows.map(|arrows| PlayerItem { id: 2, window: WINDOW_EQUIPMENT, pos: u16::from(equipment::WEAR_ARROW), count: 1, ..arrows });
    character.inventory.load(weapon.into_iter().chain(arrows).collect(), Some(tables));
    character.equipment_loaded(Some(tables));
    character
}

fn arrows(vnum: u32, moment: i32) -> Option<PlayerItem> {
    Some(PlayerItem { vnum, sockets: [moment, 0, 0, 0, 0, 0], ..PlayerItem::default() })
}

#[test]
fn an_archer_needs_a_bow_and_arrows() {
    let tables = archery_tables();
    let shoots = |weapon, arrows| assassin_with(weapon, arrows, &tables).archer_profile(Some(&tables), 1_000).is_some();
    assert!(shoots(Some(BOW), arrows(ARROW, 0)));
    assert!(shoots(Some(BOW), arrows(QUIVER, 2_000)));
    assert!(!shoots(Some(BOW), arrows(QUIVER, 1_000)), "the time of the quiver is over");
    assert!(!shoots(Some(BOW), None));
    assert!(!shoots(None, arrows(ARROW, 0)));
    assert!(!shoots(Some(DAGGER), arrows(ARROW, 0)));
    assert!(!shoots(Some(BOW), arrows(DAGGER, 0)));

    let fighter = |weapon, arrows| assassin_with(weapon, arrows, &tables).fighter(Some(&tables), 1_000);
    assert!(fighter(Some(BOW), arrows(ARROW, 0)).unwrap().is_archer());
    assert!(!fighter(Some(DAGGER), arrows(ARROW, 0)).unwrap().is_archer());
    assert_eq!(fighter(Some(BOW), None), None);
}

#[test]
fn the_bow_the_arrow_and_the_bonuses_reach_the_shot() {
    use hyunasf_protocol::generated::constants::APPLY_BOW_DISTANCE;
    use hyunasf_protocol::generated::tables::ItemApply;
    let mut tables = archery_tables();
    let bow = tables.items.get_mut(&BOW).unwrap();
    bow.applies[0] = ItemApply { kind: APPLY_BOW_DISTANCE as u8, value: 5 };
    let archer = assassin_with(Some(BOW), arrows(ARROW, 0), &tables).archer_profile(Some(&tables), 1_000).unwrap();
    assert_eq!((archer.attacker.damage_range, archer.attacker.refine_bonus, archer.attacker.arrow_damage), ((7, 29), 8, 3));
    assert_eq!((archer.shoots_from_quiver, archer.reach_bonus_meters), (false, 5));
    let from_quiver = assassin_with(Some(BOW), arrows(QUIVER, 2_000), &tables).archer_profile(Some(&tables), 1_000).unwrap();
    assert_eq!((from_quiver.shoots_from_quiver, from_quiver.attacker.arrow_damage), (true, 25));
}

#[test]
fn plain_shots_belong_to_the_assassin_and_cost_only_the_dagger_group() {
    let cost = |job: u16, skill_group: u8| PlayerCharacter::new(7, PlayerTable { job, skill_group, ..warrior().table().clone() }, 1).plain_shot_cost();
    assert_eq!([0, 1, 2].map(|group| cost(1, group)), [Some(0), Some(5), Some(0)]);
    assert_eq!(cost(5, 1), Some(5), "the assassin of the other sex");
    assert_eq!([0, 2, 3].map(|job| cost(job, 0)), [None, None, None]);
}

// --- effects that are stored, cost SP or end with a death ----------------------------------------------

/// A buff of the skill `kind` as the caster gets it.
fn timed(apply_on: usize, amount: i32, sp_cost: i32) -> SkillEffect {
    SkillEffect::Timed { apply_on: apply_on as u8, amount, flag: 21, duration_seconds: 60, sp_cost, replaces: true }
}

#[test]
fn a_toggle_skill_takes_spell_points_every_second_and_ends_when_they_are_gone() {
    let mut character = warrior(); // 260 SP
    character.apply_skill_effects(63, &[timed(POINT_ATT_GRADE_BONUS, 30, 100)]);
    let packets = character.recovery_tick();
    assert_eq!((character.points_packet().points[POINT_SP], packets.len()), (160, 1), "one change of the SP");
    character.recovery_tick();
    assert!(character.has_affect(63));
    let last = character.recovery_tick();
    assert!(!character.has_affect(63));
    assert_eq!(character.points_packet().points[POINT_SP], 60, "what is not enough is not taken");
    assert_eq!(last[0][0], game_to_client::AFFECT_REMOVE);
}

#[test]
fn a_buff_without_upkeep_leaves_the_spell_points_alone() {
    let mut character = warrior();
    character.apply_skill_effects(4, &[timed(POINT_ATT_GRADE_BONUS, 30, 0)]);
    assert!(character.recovery_tick().is_empty());
    assert_eq!(character.points_packet().points[POINT_SP], 260);
}

#[test]
fn stored_effects_run_again_with_the_time_they_had_left() {
    let mut character = warrior();
    let maximum = character.max_hit_points();
    character.apply_skill_effects(4, &[timed(POINT_MAX_HP, 500, 0)]);
    character.vitals.recover(500);
    character.recovery_tick();
    let (stored, table) = (character.stored_affects(), character.save_table(""));
    assert_eq!((stored.len(), stored[0].duration, i64::from(table.hp)), (1, 59, maximum + 500));

    let mut again = PlayerCharacter::new(1, table, 1);
    assert_eq!(again.vitals.snapshot().hit_points, maximum, "without the buff the maximum cuts the health");
    let packets = again.resume_affects(&stored, None);
    assert_eq!(packets[0][0], game_to_client::AFFECT_ADD);
    assert_eq!((again.max_hit_points(), again.vitals.snapshot().hit_points), (maximum + 500, maximum + 500));
    assert_eq!(again.affect_flags()[0], 1 << 20, "the aura is back");
    assert!(again.take_affect_changes().is_empty(), "the database knows it already");
    // The same effect is not started twice.
    assert!(again.resume_affects(&stored, None).is_empty());
}

#[test]
fn an_elixir_without_its_item_and_the_storm_of_flames_do_not_come_back() {
    let mut character = warrior();
    let elixir = |kind, item_id| AffectElement { kind, apply_value: 4, flag: item_id, duration: 1000, ..AffectElement::default() };
    character.inventory.put(PlayerItem { id: 900, window: WINDOW_INVENTORY, pos: 3, vnum: 72723, count: 1, ..PlayerItem::default() });
    let stored = [elixir(auto_recovery::AFFECT_AUTO_HP_RECOVERY, 900), elixir(auto_recovery::AFFECT_AUTO_SP_RECOVERY, 901), AffectElement { kind: 78, duration: 44, ..AffectElement::default() }];
    character.resume_affects(&stored, None);
    assert!(character.has_affect(auto_recovery::AFFECT_AUTO_HP_RECOVERY));
    assert!(!character.has_affect(auto_recovery::AFFECT_AUTO_SP_RECOVERY) && !character.has_affect(78));
    assert_eq!(character.affect_flags()[0], 0, "the item id is no look effect");
    let forgotten = |kind| AffectChange::Ended { kind, apply_on: 0 };
    assert_eq!(character.take_affect_changes(), [forgotten(auto_recovery::AFFECT_AUTO_SP_RECOVERY), forgotten(78)]);
}

#[test]
fn the_buffs_of_a_character_end_only_when_it_dies() {
    let mut character = warrior();
    character.apply_skill_effects(4, &[timed(POINT_ATT_SPEED, 20, 0)]);
    assert!(character.end_affects_of_the_dead().is_empty());
    character.vitals.take_damage(10_000_000);
    let packets = character.end_affects_of_the_dead();
    assert_eq!(packets[0][0], game_to_client::AFFECT_REMOVE);
    assert_eq!(character.update_packet().attack_speed, 100);
    assert!(character.end_affects_of_the_dead().is_empty(), "only once");
}

#[test]
fn setting_the_money_leaves_out_what_was_not_named_and_keeps_the_limits() {
    use hyunasf_protocol::generated::constants::{CHEQUE_MAX, GOLD_MAX};
    let mut character = warrior();
    let change = character.set_money(None, Some(7));
    assert_eq!((change.gold_before, change.gold, change.cheque_before, change.cheque), (50, 50, 0, 7));
    let points = character.points_packet();
    assert_eq!((points.points[POINT_GOLD], points.points[POINT_CHEQUE]), (50, 7), "the client is told both");
    let change = character.set_money(Some(u32::MAX), Some(u32::MAX));
    assert_eq!((change.gold as u32, change.cheque as u32), (GOLD_MAX, CHEQUE_MAX));
}

#[test]
fn an_item_is_taken_away_wherever_it_is() {
    let mut character = warrior();
    let item = |id, window, pos| hyunasf_protocol::generated::tables::PlayerItem { id, window, pos, vnum: 10, count: 1, ..Default::default() };
    character.inventory.load(vec![item(1, WINDOW_INVENTORY, 3), item(2, WINDOW_EQUIPMENT, 4)], None);
    for id in [1, 2] {
        let (taken, change) = character.take_away_item(id, None).unwrap();
        assert_eq!((taken.id, change.destroys), (id, vec![id]));
        assert!(!change.packets.is_empty());
        assert!(character.take_away_item(id, None).is_none());
    }
    assert_eq!(character.inventory.items().count(), 0);
}

/// Item table of the tests of the costume pages and of the button that fills the special pages.
mod special_pages {
    use super::*;
    use hyunasf_protocol::generated::constants::{COSTUME_BODY, ITEM_COSTUME, ITEM_FLAG_STACKABLE, ITEM_METIN, ITEM_SKILLBOOK, METIN_NORMAL, WEARABLE_BODY};
    use hyunasf_protocol::generated::tables::{ItemIDRangeTable, ItemTable, PlayerItem};

    const BOOK: u32 = 50300;
    const STONE: u32 = 28030;
    const POTION: u32 = 27001;
    const COSTUME: u32 = 41003;
    const FIRST_COSTUME_CELL: u16 = 1170;
    const WORN_COSTUME: Slot = (WINDOW_EQUIPMENT, equipment::WEAR_COSTUME_BODY as u16);

    fn tables() -> BootTables {
        let book = ItemTable { vnum: BOOK, kind: ITEM_SKILLBOOK as u8, size: 1, ..ItemTable::default() };
        let stone = ItemTable { vnum: STONE, kind: ITEM_METIN as u8, sub_type: METIN_NORMAL as u8, size: 1, flags: ITEM_FLAG_STACKABLE, ..ItemTable::default() };
        let potion = ItemTable { vnum: POTION, size: 1, flags: ITEM_FLAG_STACKABLE, ..ItemTable::default() };
        let costume = ItemTable { vnum: COSTUME, kind: ITEM_COSTUME as u8, sub_type: COSTUME_BODY as u8, size: 2, wear_flags: WEARABLE_BODY, ..ItemTable::default() };
        BootTables { items: [(BOOK, book), (STONE, stone), (POTION, potion), (COSTUME, costume)].into(), ..BootTables::default() }
    }

    fn ids() -> ItemIdAllocator {
        let ids = ItemIdAllocator::default();
        ids.set_range(&ItemIDRangeTable { min: 5000, max: 6000, usable_item_id_min: 5000 });
        ids
    }

    fn carried(id: u32, pos: u16, vnum: u32, count: u32) -> PlayerItem {
        PlayerItem { id, window: WINDOW_INVENTORY, pos, vnum, count, ..PlayerItem::default() }
    }

    fn warrior_with(items: Vec<PlayerItem>, tables: &BootTables) -> PlayerCharacter {
        let mut character = warrior();
        character.inventory.load(items, Some(tables));
        character
    }

    /// Where every item lies: (id, cell, count).
    fn places(character: &PlayerCharacter) -> Vec<(u32, u16, u32)> {
        let mut places: Vec<_> = character.inventory.items_of_window(WINDOW_INVENTORY).map(|item| (item.id, item.pos, item.count)).collect();
        places.sort_unstable();
        places
    }

    fn position(cell: u16) -> ItemPos {
        ItemPos { window_type: WINDOW_INVENTORY, cell }
    }

    #[test]
    fn a_new_costume_goes_onto_the_costume_pages() {
        let tables = tables();
        let mut character = warrior_with(Vec::new(), &tables);
        let (_, saves) = character.give_new_item(COSTUME, 1, crate::item_attributes::NewItemBonuses::Addon, &ids(), Some(&tables), &mut fastrand::Rng::with_seed(1)).unwrap();
        assert_eq!((saves[0].window, saves[0].pos), (WINDOW_INVENTORY, FIRST_COSTUME_CELL));
    }

    #[test]
    fn a_costume_put_on_from_its_page_comes_off_onto_it() {
        let tables = tables();
        let registry = ItemUseRegistry::standard();
        let mut character = warrior_with(vec![carried(1, FIRST_COSTUME_CELL, COSTUME, 1)], &tables);
        character.use_item(&position(FIRST_COSTUME_CELL), Some(&tables), &registry);
        assert!(character.inventory.get(WORN_COSTUME).is_some());
        character.use_item(&position(1080 + WORN_COSTUME.1), Some(&tables), &registry);
        assert_eq!(places(&character), [(1, FIRST_COSTUME_CELL, 1)]);

        // Dragged off, it may be put down on a costume page, and still on no other special page.
        character.use_item(&position(FIRST_COSTUME_CELL), Some(&tables), &registry);
        assert!(character.move_item(&position(1080 + WORN_COSTUME.1), &position(180), 0, &ids(), Some(&tables)).packets.is_empty());
        character.move_item(&position(1080 + WORN_COSTUME.1), &position(FIRST_COSTUME_CELL + 45), 0, &ids(), Some(&tables));
        assert_eq!(places(&character), [(1, FIRST_COSTUME_CELL + 45, 1)]);
    }

    #[test]
    fn a_costume_still_comes_off_when_the_costume_pages_are_full() {
        let tables = tables();
        let mut items: Vec<_> = (0..4u16).flat_map(|page| (0..4u16).flat_map(move |row| (0..5u16).map(move |column| FIRST_COSTUME_CELL + page * 45 + row * 10 + column))).zip(100..).map(|(cell, id)| carried(id, cell, COSTUME, 1)).collect();
        items.push(PlayerItem { id: 1, window: WORN_COSTUME.0, pos: WORN_COSTUME.1, vnum: COSTUME, count: 1, ..PlayerItem::default() });
        let mut character = warrior_with(items, &tables);
        character.use_item(&position(1080 + WORN_COSTUME.1), Some(&tables), &ItemUseRegistry::standard());
        assert_eq!(places(&character)[0], (1, 0, 1));
    }

    #[test]
    fn collecting_moves_what_has_special_pages_and_leaves_the_rest() {
        let tables = tables();
        let mut character = warrior_with(vec![carried(1, 0, BOOK, 1), carried(2, 1, POTION, 5), carried(3, 2, COSTUME, 1), carried(4, 50, STONE, 3), carried(5, 185, BOOK, 1)], &tables);
        let change = character.collect_special_items(&ids(), Some(&tables));
        assert_eq!(places(&character), [(1, 180, 1), (2, 1, 5), (3, FIRST_COSTUME_CELL, 1), (4, 360, 3), (5, 185, 1)]);
        let mut saved: Vec<_> = change.saves.iter().map(|item| (item.id, item.pos)).collect();
        saved.sort_unstable();
        assert_eq!(saved, [(1, 180), (3, FIRST_COSTUME_CELL), (4, 360)]);
        assert_eq!(change.info_line, None);
        assert!(character.collect_special_items(&ids(), Some(&tables)).packets.is_empty(), "nothing is left to move");
    }

    #[test]
    fn sorting_the_bag_moves_every_item_once_and_loses_none() {
        let tables = tables();
        let items = vec![carried(1, 0, COSTUME, 1), carried(2, 1, POTION, 5), carried(3, 7, STONE, 3), carried(4, 50, POTION, 9), carried(5, 185, BOOK, 1)];
        let mut character = warrior_with(items, &tables);
        crate::quickslots::set_slot(character.quickslots_mut(), 0, hyunasf_protocol::generated::tables::Quickslot { kind: 1, pos: 50 });
        let now = Instant::now();
        let change = character.sort_inventory(0..180, now, Some(&tables));
        // By type: the potions (0), the stone (metin), the costume; the book on the books' pages is not asked for.
        assert_eq!(places(&character), [(1, 3, 1), (2, 0, 5), (3, 2, 3), (4, 1, 9), (5, 185, 1)]);
        let mut saved: Vec<_> = change.saves.iter().map(|item| (item.id, item.pos)).collect();
        saved.sort_unstable();
        assert_eq!(saved, [(1, 3), (2, 0), (3, 2), (4, 1)]);
        assert!(change.destroys.is_empty());
        assert_eq!(character.quickslots_mut()[0].pos, 1, "the hotbar follows the potions");
        // The client empties every old cell before it fills the new ones.
        let headers: Vec<u8> = change.packets.iter().take(8).map(|packet| packet[0]).collect();
        assert_eq!(headers, [[game_to_client::ITEM_DEL; 4], [game_to_client::ITEM_SET; 4]].concat());

        assert_eq!(character.sort_inventory(0..180, now + Duration::from_secs(9), Some(&tables)).info_line, Some("[LS;4025]"));
        let again = character.sort_inventory(0..180, now + Duration::from_secs(10), Some(&tables));
        assert!(again.packets.is_empty() && again.info_line.is_none(), "everything is in order already");
    }

    #[test]
    fn sorting_leaves_the_item_of_the_pet_where_it_is() {
        let tables = tables();
        let mut character = warrior_with(vec![carried(1, 0, BOOK, 1), carried(2, 30, POTION, 5)], &tables);
        character.active_pet_item = Some(1);
        character.sort_inventory(0..180, Instant::now(), Some(&tables));
        assert_eq!(places(&character), [(1, 0, 1), (2, 1, 5)]);
    }

    #[test]
    fn what_lies_on_the_table_of_a_trade_stays_where_it_is() {
        let tables = tables();
        let mut character = warrior_with(vec![carried(1, 3, BOOK, 1), carried(2, 30, POTION, 5), carried(3, 40, POTION, 9)], &tables);
        character.inventory.set_offered([1, 2].into());
        assert!(character.collect_special_items(&ids(), Some(&tables)).packets.is_empty());
        character.sort_inventory(0..180, Instant::now(), Some(&tables));
        assert_eq!(places(&character), [(1, 3, 1), (2, 30, 5), (3, 0, 9)]);
    }

    #[test]
    fn collected_items_do_not_join_a_stack_on_the_table_of_a_trade() {
        let tables = tables();
        let mut character = warrior_with(vec![carried(1, 0, STONE, 10), carried(2, 360, STONE, 5)], &tables);
        character.inventory.set_offered([2].into());
        character.collect_special_items(&ids(), Some(&tables));
        assert_eq!(places(&character), [(1, 361, 10), (2, 360, 5)]);
    }

    #[test]
    fn the_dead_do_not_sort() {
        let tables = tables();
        let mut character = warrior_with(vec![carried(2, 30, POTION, 5)], &tables);
        character.vitals.take_damage(i64::MAX / 2);
        assert!(character.sort_inventory(0..180, Instant::now(), Some(&tables)).packets.is_empty());
        assert_eq!(places(&character), [(2, 30, 5)]);
    }

    #[test]
    fn collected_stacks_join_their_like_before_they_take_a_cell() {
        let tables = tables();
        let mut character = warrior_with(vec![carried(1, 0, STONE, 10), carried(2, 1, STONE, 7), carried(3, 360, STONE, STACK_LIMIT - 4)], &tables);
        let change = character.collect_special_items(&ids(), Some(&tables));
        assert_eq!(places(&character), [(1, 361, 13), (3, 360, STACK_LIMIT)], "no stone is lost or made");
        assert_eq!(change.destroys, [2]);
    }

    #[test]
    fn what_finds_no_room_stays_in_the_bag_and_the_player_is_told() {
        let tables = tables();
        let mut items: Vec<_> = (180..360u16).map(|cell| carried(1000 + u32::from(cell), cell, BOOK, 1)).collect();
        items.extend([carried(1, 0, BOOK, 1), carried(2, 1, STONE, 1)]);
        let mut character = warrior_with(items, &tables);
        let change = character.collect_special_items(&ids(), Some(&tables));
        assert_eq!(change.info_line, Some(NO_ROOM_LINE));
        assert_eq!(places(&character)[..2], [(1, 0, 1), (2, 360, 1)], "the stone still moves");
    }
}

#[test]
fn spell_points_come_back_up_to_the_maximum() {
    let mut character = warrior();
    let maximum = character.max_spell_points();
    character.table.sp = 0;
    let packet = character.recover_spell_points(Activity::Resting).expect("something came back");
    let gained = i64::from(character.table.sp);
    assert!(gained > 0);
    assert_eq!(packet, character.point_change(POINT_SP, gained, gained));

    character.table.sp = maximum as i32 - 1;
    assert_eq!(character.recover_spell_points(Activity::Resting), Some(character.point_change(POINT_SP, 1, maximum)));
    assert_eq!(i64::from(character.table.sp), maximum);
    assert_eq!(character.recover_spell_points(Activity::Resting), None, "nothing is missing");
}

#[test]
fn a_wounded_warrior_gets_fewer_spell_points_while_it_rests() {
    let mut character = warrior();
    character.vitals.recover(i64::MAX);
    let hundredth = character.max_spell_points() as i32 / 100;
    character.table.sp = 0;
    character.recover_spell_points(Activity::Resting);
    assert_eq!(character.table.sp, 9 + hundredth);
    character.vitals.take_damage(1);
    character.table.sp = 0;
    character.recover_spell_points(Activity::Resting);
    assert_eq!(character.table.sp, 2 + hundredth);
}

#[test]
fn the_dead_the_poisoned_and_the_bleeding_get_nothing_back() {
    let mut dead = warrior();
    dead.table.sp = 0;
    dead.vitals.take_damage(i64::MAX);
    assert_eq!(dead.recover_spell_points(Activity::Resting), None);
    // Original `AFF_POISON`, `AFF_BLEEDING`; slowness (5) does not matter.
    for (flag, recovers) in [(4, false), (47, false), (5, true)] {
        let mut character = warrior();
        character.table.sp = 0;
        character.vitals.take_damage(100);
        character.add_affect(Affect { kind: 900, apply_on: 0, value: 0, seconds_left: 30, flag, sp_cost: 0, item_id: 0 });
        assert_eq!(character.recover_spell_points(Activity::Resting).is_some(), recovers, "affect flag {flag}");
        assert_eq!(character.recover_hit_points(Activity::Resting).is_some(), recovers, "affect flag {flag}");
    }
}

/// Original `ComputeRolePoint`: the tanker of a party is harder to kill, as long as it is the tanker.
#[test]
fn the_role_in_a_party_adds_to_the_points_and_the_party_is_seen() {
    let mut character = warrior();
    let (alone, tanker) = (character.max_hit_points(), RoleBonuses { hit_points: 100, ..RoleBonuses::default() });
    assert_eq!(character.character_add_packet().state_flag, 0);
    assert!(!character.set_party(Some(tanker)).expect("it is in a party now").is_empty());
    assert_eq!(character.max_hit_points(), alone + 100);
    assert_eq!(character.character_add_packet().state_flag, ADD_CHARACTER_STATE_PARTY as u8);
    assert_eq!(character.set_party(Some(tanker)), None, "nothing new");
    assert!(character.set_party(None).is_some());
    assert_eq!((character.max_hit_points(), character.character_add_packet().state_flag), (alone, 0));
}

#[test]
fn a_weapon_is_handed_over_only_when_the_costume_on_it_finds_room() {
    use hyunasf_protocol::generated::constants::{COSTUME_WEAPON, ITEM_COSTUME, ITEM_WEAPON, WEARABLE_WEAPON};
    use hyunasf_protocol::generated::tables::{ItemTable, PlayerItem};
    let sword = ItemTable { vnum: 10, kind: ITEM_WEAPON as u8, wear_flags: WEARABLE_WEAPON, size: 2, ..ItemTable::default() };
    let skin = ItemTable { vnum: 40_101, kind: ITEM_COSTUME as u8, sub_type: COSTUME_WEAPON as u8, size: 2, ..ItemTable::default() };
    let potion = ItemTable { vnum: 101, size: 1, ..ItemTable::default() };
    let tables = BootTables { items: [(10, sword), (40_101, skin), (101, potion)].into(), ..BootTables::default() };
    let worn = |id, cell: u8, vnum| PlayerItem { id, window: WINDOW_EQUIPMENT, pos: u16::from(cell), vnum, count: 1, ..PlayerItem::default() };
    let weapon_slot = (WINDOW_EQUIPMENT, u16::from(equipment::WEAR_WEAPON));
    let dressed = vec![worn(1, equipment::WEAR_WEAPON, 10), worn(2, equipment::WEAR_COSTUME_WEAPON, 40_101)];

    let mut character = warrior();
    character.inventory.load(dressed.clone(), Some(&tables));
    let (item, change) = character.hand_over_item(weapon_slot, &tables);
    assert_eq!((item.map(|item| item.id), character.inventory.len()), (Some(1), 1));
    assert!(change.destroys.is_empty(), "it changes hands, it is not deleted");
    assert_eq!(change.saves.iter().map(|item| (item.id, item.window)).collect::<Vec<_>>(), [(2, WINDOW_INVENTORY)]);

    // Every carried cell is taken, the costume pages too: the costume stays on, and the weapon with it.
    let mut character = warrior();
    let full = (0..1080).chain(SpecialInventoryKind::Costumes.cells()).map(|cell| PlayerItem { id: 100 + u32::from(cell), window: WINDOW_INVENTORY, pos: cell, vnum: 101, count: 1, ..PlayerItem::default() });
    character.inventory.load(dressed.into_iter().chain(full).collect(), Some(&tables));
    let (item, change) = character.hand_over_item(weapon_slot, &tables);
    assert_eq!((item, change.info_line), (None, Some(NO_ROOM_LINE)));
    assert!(character.inventory.get(weapon_slot).is_some());
}
