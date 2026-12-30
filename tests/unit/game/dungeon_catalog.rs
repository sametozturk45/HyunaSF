//! Unit tests of `src/game/src/dungeon_catalog.rs`; compiled into that module as its `tests` child.

use super::*;

use hyunasf_protocol::generated::tables::PlayerItem;

use crate::spawn_rules::parse_spawn_file;

const NOW: i64 = 1_800_000_000;
const TICKET: u32 = 30_319;

fn text(levels: &str, tickets: &str) -> String {
    format!(
        r#"{{"6191": {{"name": "Nemere", "levelrange": {levels}, "group": false, "cooldown": 3600, "ticket": {tickets}, "regen_file": "data/dungeon/dungeoninfo/dungeon_6191.txt",
        "base_map_idx": 61, "base_x": 409300, "base_y": 158100, "map_idx": 215, "x": 529300, "y": 178300, "dungeon_max_time": 3600}}}}"#
    )
}

fn dungeon(tickets: &str) -> Dungeon {
    let (catalog, problems) = DungeonCatalog::parse(&text("[75, 99]", tickets));
    assert_eq!(problems, Vec::<String>::new());
    catalog.dungeon(6191).unwrap().clone()
}

fn inventory(tickets: u32) -> Inventory {
    let mut inventory = Inventory::default();
    inventory.put(PlayerItem { id: 1, window: 1, pos: 3, vnum: TICKET, count: tickets, ..PlayerItem::default() });
    inventory
}

fn check(dungeon: &Dungeon, change: impl FnOnce(&mut Visitor), quests: &PlayerQuests, inventory: &Inventory) -> Result<(), EntryRefusal> {
    let mut visitor = Visitor { level: 75, gold: ENTRANCE_FEE, inventory, quests, is_occupied: false, now_unix_seconds: NOW };
    change(&mut visitor);
    dungeon.check_entry(&visitor)
}

#[test]
fn a_dungeon_is_read_with_its_places_and_its_file() {
    let dungeon = dungeon("[[30319, 3], [30324, 1]]");
    assert_eq!((dungeon.entrance, dungeon.exit), (MapPlace { map_index: 215, x: 529_300, y: 178_300 }, MapPlace { map_index: 61, x: 409_300, y: 158_100 }));
    assert_eq!((dungeon.name.as_str(), dungeon.spawn_file.as_str(), dungeon.minimum_level, dungeon.cooldown_seconds, dungeon.time_limit_seconds, dungeon.is_for_parties), ("Nemere", "dungeon/dungeoninfo/dungeon_6191.txt", 75, 3600, 3600, false));
    assert_eq!(dungeon.tickets, [Ticket { vnum: TICKET, count: 3 }, Ticket { vnum: 30_324, count: 1 }]);
}

#[test]
fn a_dungeon_with_something_missing_is_left_out_and_reported() {
    let problem = |text: &str| {
        let (catalog, problems) = DungeonCatalog::parse(text);
        assert_eq!(catalog.dungeons().count(), 0);
        problems.join("; ")
    };
    assert_eq!(problem(&text("[75, 99]", "[]").replace("\"x\"", "\"z\"")), "dungeon 6191: `x` is missing");
    assert_eq!(problem(&text("[]", "[]")), "dungeon 6191: `levelrange` cannot be used");
    assert_eq!(problem(&text("[1, 2]", "[[1, 1], [2, 1], [3, 1], [4, 1]]")), "dungeon 6191: `ticket` cannot be used");
    assert_eq!(problem(&text("[1, 2]", "[]").replace("6191\":", "boss\":")), "dungeon boss: its key is no monster number");
    assert_eq!(problem("{"), "the name of a member is missing at byte 1");
}

#[test]
fn whoever_has_everything_goes_in_and_no_level_is_too_high() {
    let (dungeon, quests) = (dungeon("[[30319, 3]]"), PlayerQuests::default());
    assert_eq!(check(&dungeon, |_| {}, &quests, &inventory(3)), Ok(()));
    assert_eq!(check(&dungeon, |visitor| visitor.level = 250, &quests, &inventory(3)), Ok(()));
}

#[test]
fn each_condition_has_its_own_refusal_and_the_first_one_is_told() {
    let (dungeon, free, tickets) = (dungeon("[[30319, 3]]"), PlayerQuests::default(), inventory(3));
    let mut cooling = PlayerQuests::default();
    cooling.set_flag(&cooldown_flag(6191), NOW as i32 + 1);
    assert_eq!(check(&dungeon, |visitor| visitor.gold -= 1, &cooling, &tickets), Err(EntryRefusal::NotEnoughGold));
    assert_eq!(check(&dungeon, |visitor| visitor.is_occupied = true, &cooling, &tickets), Err(EntryRefusal::CoolingDown));
    assert_eq!(check(&dungeon, |visitor| visitor.now_unix_seconds += 1, &cooling, &tickets), Ok(()), "the time is over");
    assert_eq!(check(&dungeon, |visitor| (visitor.is_occupied, visitor.level) = (true, 1), &free, &tickets), Err(EntryRefusal::Occupied));
    assert_eq!(check(&dungeon, |visitor| visitor.level = 74, &free, &inventory(2)), Err(EntryRefusal::LevelTooLow { minimum_level: 75 }));
    assert_eq!(check(&dungeon, |_| {}, &free, &inventory(2)), Err(EntryRefusal::NotEnoughTickets));
    assert_eq!(EntryRefusal::LevelTooLow { minimum_level: 75 }.line(), "[LS;4087;75;99]");
}

#[test]
fn a_visit_goes_into_the_records() {
    let mut quests = PlayerQuests::default();
    let records = |quests: &PlayerQuests| (quests.flag("dungeon.6191_fastest"), quests.flag("dungeon.6191_completed"));
    record_completion(&mut quests, 6191, 100);
    record_completion(&mut quests, 6191, 120);
    assert_eq!(records(&quests), (100, 2), "a slower one counts but is no record");
    record_completion(&mut quests, 6191, 90);
    record_completion(&mut quests, 6191, 0);
    assert_eq!(records(&quests), (90, 4));
}

#[test]
fn only_the_hardest_hit_is_kept() {
    let mut quests = PlayerQuests::default();
    for damage in [500, 300, 0, 700] {
        record_damage(&mut quests, 6191, damage);
    }
    assert_eq!(quests.flag("dungeon.6191_damage"), 700);
}

#[test]
fn monsters_come_once_and_attack_unless_they_stand_on_a_point() {
    let (rules, _) = parse_spawn_file("m 176 195 10 1 0 0 3600s 100 1 6191\nma 10 10 0 0 0 0 60s 100 1 101", (0, 0));
    let spawns = dungeon_spawns(rules);
    assert_eq!(spawns.iter().map(|rule| (rule.vnum, rule.respawn_seconds, rule.aggressive)).collect::<Vec<_>>(), [(6191, 0, true), (101, 0, false)]);
}
