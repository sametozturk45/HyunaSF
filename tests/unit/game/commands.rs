//! Unit tests of `src/game/src/commands.rs`; compiled into that module as its `tests` child.

use super::*;
use hyunasf_protocol::generated::constants::{ITEM_WEAPON, WEARABLE_WEAPON};
use hyunasf_protocol::generated::tables::{ItemIDRangeTable, ItemTable, PlayerTable};
use hyunasf_protocol::wire::FixedCString;

fn tables() -> BootTables {
    let potion = ItemTable { vnum: 27001, size: 1, flags: ITEM_FLAG_STACKABLE, ..ItemTable::default() };
    let sword = ItemTable { vnum: 11, size: 3, kind: ITEM_WEAPON as u8, wear_flags: WEARABLE_WEAPON, ..ItemTable::default() };
    BootTables { items: [(27001, potion), (11, sword)].into(), ..BootTables::default() }
}

fn ids() -> ItemIdAllocator {
    let ids = ItemIdAllocator::default();
    ids.set_range(&ItemIDRangeTable { min: 1000, max: 2000, usable_item_id_min: 1000 });
    ids
}

fn character() -> PlayerCharacter {
    PlayerCharacter::new(1, PlayerTable { id: 7, name: FixedCString::from_text("Hyuna"), level: 1, gold: 10, ..PlayerTable::default() }, 1)
}

fn run(line: &str, level: GmLevel, character: &mut PlayerCharacter) -> Option<CommandOutcome> {
    let (tables, ids) = (tables(), ids());
    let (world, regions) = (World::default(), MapRegions::default());
    CommandRegistry::standard().execute(line, level, &mut CommandContext { character, tables: Some(&tables), item_ids: &ids, world: &world, regions: &regions, emotions: &EmotionStage::default(), random: &mut fastrand::Rng::with_seed(1) })
}

#[test]
fn goto_counts_meters_from_the_corner_of_the_current_map() {
    use crate::map_regions::MapRegion;
    let regions = MapRegions::new(vec![MapRegion { index: 1, name: "a1".into(), start_x: 409_600, start_y: 896_000, end_x: 512_000, end_y: 1_024_000, spawn: (0, 0) }]);
    let (tables, ids, world) = (tables(), ids(), World::default());
    let mut hyuna = PlayerCharacter::new(1, PlayerTable { x: 450_000, y: 950_000, ..PlayerTable::default() }, 1);
    let mut context = CommandContext { character: &mut hyuna, tables: Some(&tables), item_ids: &ids, world: &world, regions: &regions, emotions: &EmotionStage::default(), random: &mut fastrand::Rng::with_seed(1) };
    let outcome = CommandRegistry::standard().execute("goto 10 20", GmLevel::LOW_WIZARD, &mut context).unwrap();
    assert_eq!(outcome.warp, Some(WarpPlace::shared(409_600 + 1_000, 896_000 + 2_000)));
    // In a private copy of the map it goes to a place of that copy.
    context.character.set_map_index(10_003);
    let outcome = CommandRegistry::standard().execute("goto 10 20", GmLevel::LOW_WIZARD, &mut context).unwrap();
    assert_eq!(outcome.warp, Some(WarpPlace { x: 409_600 + 1_000, y: 896_000 + 2_000, instance: Some(10_003) }));
    let usage = CommandRegistry::standard().execute("goto 10", GmLevel::LOW_WIZARD, &mut context).unwrap();
    assert!(usage.warp.is_none() && usage.messages[0].starts_with("Usage"));
}

#[test]
fn goto_needs_a_known_map_and_warp_needs_somebody_who_is_in_the_game() {
    let mut hyuna = character();
    assert_eq!(run("goto 1 1", GmLevel::LOW_WIZARD, &mut hyuna).unwrap().messages, ["You are on no known map."]);
    assert_eq!(run("warp Nobody", GmLevel::LOW_WIZARD, &mut hyuna).unwrap().messages, ["There is no one by the name of Nobody."]);
    assert!(run("warp Nova", GmLevel::PLAYER, &mut hyuna).is_none(), "players cannot warp");
}

#[test]
fn a_private_map_is_opened_by_its_number_and_only_by_the_highest_game_masters() {
    let mut hyuna = character();
    assert_eq!(run("private 351", GmLevel::IMPLEMENTOR, &mut hyuna).unwrap().private_map, Some(351));
    let usage = run("private", GmLevel::IMPLEMENTOR, &mut hyuna).unwrap();
    assert_eq!((usage.private_map, usage.messages[0].as_str()), (None, "Usage: private <map index>"));
    assert!(run("private 351", GmLevel::GOD, &mut hyuna).is_none());
}

#[test]
fn the_dungeon_window_asks_for_a_dungeon_and_nonsense_is_passed_over() {
    let mut hyuna = character();
    let mut asked = |line: &str| {
        let outcome = run(line, GmLevel::PLAYER, &mut hyuna).unwrap();
        assert_eq!(outcome.messages, Vec::<String>::new());
        outcome.dungeon
    };
    assert_eq!(asked("dungeon_info create 6191 0"), Some(DungeonCommand::Enter { boss_vnum: 6191, is_test: false }));
    assert_eq!(asked("dungeon_info create 6191 1"), Some(DungeonCommand::Enter { boss_vnum: 6191, is_test: true }));
    for line in ["dungeon_info", "dungeon_info create 6191", "dungeon_info create Nemere 0", "dungeon_info create 6191 yes", "dungeon_info open 6191 0"] {
        assert_eq!(asked(line), None, "{line}");
    }
}

#[test]
fn warp_and_reset_name_the_other_character_they_are_aimed_at() {
    let (tables, ids, regions) = (tables(), ids(), MapRegions::default());
    let world = std::sync::Arc::new(World::default());
    let (_nova, _inbox) = world.join(77, "Nova", 1, 300, 400, Vec::new());
    world.attach_player_id(77, 901);
    let mut hyuna = character();
    let mut context = CommandContext { character: &mut hyuna, tables: Some(&tables), item_ids: &ids, world: &world, regions: &regions, emotions: &EmotionStage::default(), random: &mut fastrand::Rng::with_seed(1) };
    let mut target_of = |line: &str| CommandRegistry::standard().execute(line, GmLevel::IMPLEMENTOR, &mut context).unwrap().target;
    let nova = Some(EventCounterpart { character_id: 901, name: "Nova".into() });
    assert_eq!(target_of("warp nova"), nova);
    assert_eq!(target_of("resetalldata nova"), nova);
    assert_eq!(target_of("resetalldata"), None, "the own character is no counterpart");
    assert_eq!(target_of("warp Nobody"), None);
}

#[test]
fn the_item_command_creates_a_stack_on_a_free_cell() {
    let mut hyuna = character();
    let outcome = run("item 27001 50", GmLevel::GOD, &mut hyuna).unwrap();
    assert_eq!(outcome.saves.len(), 1);
    let created = &outcome.saves[0];
    assert_eq!((created.id, created.vnum, created.count, created.pos, created.owner), (1000, 27001, 50, 0, 7));
    assert_eq!(outcome.packets.len(), 1);
    // A weapon does not stack, and a three row item takes cells 1, 6 and 11 (cell 0 is taken).
    let outcome = run("item 11 5", GmLevel::GOD, &mut hyuna).unwrap();
    assert_eq!((outcome.saves[0].count, outcome.saves[0].pos), (1, 1));
}

#[test]
fn the_item_command_refuses_unknown_items_and_bad_input() {
    let mut hyuna = character();
    assert_eq!(run("item 999", GmLevel::GOD, &mut hyuna).unwrap().messages, ["#999 item not exist by that vnum."]);
    assert_eq!(run("item", GmLevel::GOD, &mut hyuna).unwrap().messages, ["Usage: item <item vnum> [count]"]);
    assert_eq!(run("item abc", GmLevel::GOD, &mut hyuna).unwrap().messages, ["Usage: item <item vnum> [count]"]);
}

#[test]
fn commands_need_their_level_and_unknown_ones_look_the_same() {
    let mut hyuna = character();
    assert!(run("item 27001", GmLevel::HIGH_WIZARD, &mut hyuna).is_none(), "item needs a god");
    assert!(run("item 27001", GmLevel::PLAYER, &mut hyuna).is_none());
    assert!(run("dance", GmLevel::IMPLEMENTOR, &mut hyuna).is_none());
    assert!(run("", GmLevel::IMPLEMENTOR, &mut hyuna).is_none());
}

#[test]
fn gold_and_level_change_the_points_the_client_shows() {
    use crate::point_types::{POINT_GOLD, POINT_LEVEL};
    use hyunasf_protocol::generated::game_to_client::Points;
    let mut hyuna = character();
    let points = |outcome: &CommandOutcome| Points::decode(&mut &outcome.packets[0][..]).unwrap().points;
    assert_eq!(points(&run("gold 90", GmLevel::IMPLEMENTOR, &mut hyuna).unwrap())[POINT_GOLD], 100);
    assert_eq!(points(&run("gold -1000", GmLevel::IMPLEMENTOR, &mut hyuna).unwrap())[POINT_GOLD], 0, "never below zero");
    let outcome = run("level 300", GmLevel::LOW_WIZARD, &mut hyuna).unwrap();
    assert_eq!(points(&outcome)[POINT_LEVEL], 250, "clamped to the highest level");
    assert_eq!(outcome.messages, ["Level is now 250."]);
    assert!(run("gold 5", GmLevel::GOD, &mut hyuna).is_none(), "gold is for implementors only");
}

#[test]
fn restarting_revives_only_the_dead_and_the_town_restart_warps() {
    let mut hyuna = character();
    // A living character only gets the dialog closed.
    let living = run("restart_here", GmLevel::PLAYER, &mut hyuna).unwrap();
    assert_eq!(living.packets.len(), 1);
    assert!(living.warp.is_none());
    // A dead one has to wait a moment first.
    hyuna.vitals.take_damage(1_000_000);
    assert!(hyuna.vitals.is_dead());
    let too_early = run("restart_here", GmLevel::PLAYER, &mut hyuna).unwrap();
    assert_eq!(too_early.messages, ["[LS;516;5]"]);
    assert!(hyuna.vitals.is_dead() && !too_early.revived);
    // After the wait it is back with ten hit points.
    *hyuna.vitals.died_at_for_tests() = Some(std::time::Instant::now() - std::time::Duration::from_secs(10));
    let revived = run("restart_here", GmLevel::PLAYER, &mut hyuna).unwrap();
    assert!(revived.revived);
    assert!(!hyuna.vitals.is_dead());
    let snapshot = hyuna.vitals.snapshot();
    assert_eq!(snapshot.hit_points, 10, "it stands up with a few hit points only");
    assert_eq!(revived.packets.len(), 2, "the dialog closes and the hit points change");
    // The town restart waits longer: ten seconds. It needs a map under the character; without one it just revives.
    hyuna.vitals.revive(10, std::time::Duration::ZERO);
    hyuna.vitals.take_damage(1_000_000);
    *hyuna.vitals.died_at_for_tests() = Some(std::time::Instant::now() - std::time::Duration::from_secs(5));
    let waiting = run("restart_town", GmLevel::PLAYER, &mut hyuna).unwrap();
    assert_eq!(waiting.messages, ["[LS;516;5]"], "five of the ten seconds are over");
    *hyuna.vitals.died_at_for_tests() = Some(std::time::Instant::now() - std::time::Duration::from_secs(11));
    let town = run("restart_town", GmLevel::PLAYER, &mut hyuna).unwrap();
    assert!(!hyuna.vitals.is_dead() && town.warp.is_none());
}

#[test]
fn a_high_wizard_calls_monsters_by_the_long_or_the_short_name_and_at_most_twenty_at_once() {
    const WOLF: u32 = 101;
    let mut tables = tables();
    tables.mobs.insert(WOLF, crate::mob_test_support::mob(WOLF, 0, 100));
    let (ids, world, regions) = (ids(), World::default(), MapRegions::default());
    let mut hyuna = character();
    let mut context = CommandContext { character: &mut hyuna, tables: Some(&tables), item_ids: &ids, world: &world, regions: &regions, emotions: &EmotionStage::default(), random: &mut fastrand::Rng::with_seed(1) };
    let registry = CommandRegistry::standard();

    assert_eq!(registry.execute("m 101", GmLevel::HIGH_WIZARD, &mut context).unwrap().summon, Some(MonsterSummon { vnum: WOLF, count: 1 }));
    assert_eq!(registry.execute("mob 101 5", GmLevel::HIGH_WIZARD, &mut context).unwrap().summon, Some(MonsterSummon { vnum: WOLF, count: 5 }));
    assert_eq!(registry.execute("m 101 500", GmLevel::HIGH_WIZARD, &mut context).unwrap().summon, Some(MonsterSummon { vnum: WOLF, count: 20 }));
    let unknown = registry.execute("m 999", GmLevel::HIGH_WIZARD, &mut context).unwrap();
    assert!(unknown.summon.is_none() && unknown.messages == ["#999 mob not exist by that vnum."]);
    assert!(registry.execute("m", GmLevel::HIGH_WIZARD, &mut context).unwrap().messages[0].starts_with("Usage"));
    assert!(registry.execute("m 101", GmLevel::WIZARD, &mut context).is_none(), "a plain wizard may not call monsters");
}

#[test]
fn an_emotion_goes_to_everybody_around_as_a_command_line() {
    let mut hyuna = character();
    let outcome = run("dance1", GmLevel::PLAYER, &mut hyuna).unwrap();
    assert!(outcome.messages.is_empty() && outcome.packets.is_empty());
    assert_eq!(outcome.packets_around, [chat::chat_packet(chat::CHAT_TYPE_COMMAND, 0, 0, "dance1 1 0")]);
    // An emotion for two without a partner in sight is refused with the original's line.
    assert_eq!(run("kiss Nobody", GmLevel::PLAYER, &mut hyuna).unwrap().messages, ["[LS;436]"]);
}

#[test]
fn a_core_that_asks_for_an_emotion_mask_refuses_a_bare_face() {
    let (tables, ids, world, regions) = (tables(), ids(), World::default(), MapRegions::default());
    let stage = EmotionStage::new(true);
    let mut hyuna = character();
    let mut context = CommandContext { character: &mut hyuna, tables: Some(&tables), item_ids: &ids, world: &world, regions: &regions, emotions: &stage, random: &mut fastrand::Rng::with_seed(1) };
    let outcome = CommandRegistry::standard().execute("clap", GmLevel::PLAYER, &mut context).unwrap();
    assert_eq!(outcome.messages, ["[LS;414]"]);
    assert!(outcome.packets_around.is_empty());
}

#[test]
fn an_emotion_for_two_is_shown_once_the_partner_allowed_it() {
    use std::sync::Arc;
    let (tables, ids, regions, stage) = (tables(), ids(), MapRegions::default(), EmotionStage::default());
    let world = Arc::new(World::default());
    // Hyuna (race 4, a woman) and Nova (race 0, a man) stand a metre apart.
    let mut hyuna = PlayerCharacter::new(1, PlayerTable { id: 7, name: FixedCString::from_text("Hyuna"), job: 4, x: 1_000, y: 1_000, ..PlayerTable::default() }, 1);
    let mut nova = PlayerCharacter::new(2, PlayerTable { id: 8, name: FixedCString::from_text("Nova"), job: 0, x: 1_100, y: 1_000, ..PlayerTable::default() }, 1);
    let (_hyuna_member, _hyuna_inbox) = world.join(1, "Hyuna", 1, 1_000, 1_000, Vec::new());
    let (_nova_member, _nova_inbox) = world.join(2, "Nova", 1, 1_100, 1_000, Vec::new());
    world.attach_race(1, 4);
    world.attach_race(2, 0);
    let registry = CommandRegistry::standard();
    let run_as = |character: &mut PlayerCharacter, line: &str| registry.execute(line, GmLevel::PLAYER, &mut CommandContext { character, tables: Some(&tables), item_ids: &ids, world: &world, regions: &regions, emotions: &stage, random: &mut fastrand::Rng::with_seed(1) }).unwrap();
    assert_eq!(run_as(&mut hyuna, "kiss nova").messages, ["[LS;481]"], "Nova has not agreed yet");
    assert!(run_as(&mut nova, "emotion_allow 1").messages.is_empty());
    assert_eq!(run_as(&mut hyuna, "kiss nova").packets_around, [chat::chat_packet(chat::CHAT_TYPE_COMMAND, 0, 0, "kiss 1 2")]);
    // Hyuna's kiss is her agreement: Nova needs no command of hers.
    assert_eq!(run_as(&mut nova, "french_kiss Hyuna").packets_around, [chat::chat_packet(chat::CHAT_TYPE_COMMAND, 0, 0, "french_kiss 2 1")]);
}
