//! Unit tests of `src/db/src/item_award.rs`; compiled into that module as its `tests` child.

use super::*;
use hyunasf_protocol::generated::tables::ItemLimit;

/// Scripted randomness: integers come from a queue, the gaussian is fixed.
struct Scripted {
    integers: Vec<i32>,
    gaussian: f32,
}

impl AwardRandom for Scripted {
    fn integer_in(&mut self, min: i32, max: i32) -> i32 {
        let value = if self.integers.is_empty() { min } else { self.integers.remove(0) };
        assert!((min..=max).contains(&value), "scripted value {value} outside {min}..={max}");
        value
    }

    fn gaussian(&mut self, _mean: f32, _deviation: f32) -> f32 {
        self.gaussian
    }
}

fn award(vnum: u32) -> ItemAward {
    ItemAward { id: 1, login: "tester".into(), vnum, count: 1, sockets: [0; 3], why: String::new(), taken: false, mall: true, attributes: [(0, 0); ITEM_ATTRIBUTE_SLOTS] }
}

fn quiet() -> Scripted {
    Scripted { integers: vec![], gaussian: 0.0 }
}

#[test]
fn command_is_the_bracketed_prefix() {
    assert_eq!(command_of("[GIFT]Happy birthday"), "GIFT");
    assert_eq!(command_of("[GIFT"), "GIFT");
    assert_eq!(command_of("no command"), "");
    assert_eq!(command_of("[ABCDEFGHIJKLMNOPQRSTUVWXYZ]"), "ABCDEFGHIJKLMNOPQRS");
}

#[test]
fn registry_skips_known_ids_announces_gifts_and_tracks_the_highest_id() {
    let registry = ItemAwardRegistry::default();
    let gift = ItemAward { id: 5, ..award(100) }.with_why("[GIFT]x");
    let notices = registry.merge_loaded(vec![gift.clone(), ItemAward { id: 3, mall: false, ..award(101) }]);
    assert_eq!(notices, vec![GiftNotice { login: "tester".into(), command: "GIFT".into(), vnum: 100 }]);
    assert_eq!(registry.last_loaded_id(), 5);
    assert!(registry.merge_loaded(vec![gift]).is_empty(), "a known id is not announced twice");

    // Safebox and mall awards are kept apart; delivered ones drop out of the pending list only.
    assert_eq!(registry.pending_for("tester", true).iter().map(|a| a.id).collect::<Vec<_>>(), vec![5]);
    assert_eq!(registry.pending_for("tester", false).iter().map(|a| a.id).collect::<Vec<_>>(), vec![3]);
    registry.mark_taken(5);
    assert!(registry.pending_for("tester", true).is_empty());
    assert_eq!(registry.gift_notices_for("tester").len(), 1, "announcements ignore the taken flag, like the original");

    assert!(registry.remove(5));
    assert!(!registry.remove(5));
    assert!(registry.gift_notices_for("tester").is_empty());
}

#[test]
fn unstackable_items_come_as_one_and_stacks_are_capped() {
    let plain = ItemTable::default();
    let stacking = ItemTable { flags: ITEM_FLAG_STACKABLE, ..ItemTable::default() };
    let many = ItemAward { count: 5000, ..award(1) };
    assert_eq!(prepare_award_item(&many, &plain, &[], 0, &mut quiet()).count, 1);
    assert_eq!(prepare_award_item(&many, &stacking, &[], 0, &mut quiet()).count, ITEM_MAX_COUNT);
    assert_eq!(prepare_award_item(&ItemAward { count: 0, ..award(1) }, &stacking, &[], 0, &mut quiet()).count, 1);
}

#[test]
fn real_time_items_start_their_timer_unless_the_award_set_one() {
    let mut table = ItemTable { limits: [ItemLimit { kind: LIMIT_REAL_TIME as u8, value: 3600 }, ItemLimit::default()], ..ItemTable::default() };
    assert_eq!(prepare_award_item(&award(1), &table, &[], 1000, &mut quiet()).sockets[0], 4600);
    table.limits[0].value = 0;
    assert_eq!(prepare_award_item(&award(1), &table, &[], 1000, &mut quiet()).sockets[0], 1000 + DEFAULT_REAL_TIME_SECONDS);
    let preset = ItemAward { sockets: [77, 0, 0], ..award(1) };
    assert_eq!(prepare_award_item(&preset, &table, &[], 1000, &mut quiet()).sockets[0], 77);

    table.limits[0] = ItemLimit { kind: LIMIT_TIMER_BASED_ON_WEAR as u8, value: 90 };
    assert_eq!(prepare_award_item(&award(1), &table, &[], 1000, &mut quiet()).sockets[0], 90, "wear timers are durations, not deadlines");
}

#[test]
fn socketable_equipment_gets_usable_sockets_but_stored_socket_two_is_untouched() {
    let mut table = ItemTable { gain_socket_pct: 2, ..ItemTable::default() };
    let prepared = prepare_award_item(&award(1), &table, &[], 0, &mut quiet());
    // CheckItemSocket changes the award's sockets 0 and 1; socket 2 of the stored item keeps its own rule.
    assert_eq!(prepared.sockets, [1, 1, 0]);
    table.gain_socket_pct = 9;
    assert_eq!(prepare_award_item(&award(1), &table, &[], 0, &mut quiet()).sockets, [1, 1, 0], "at most three sockets");
}

#[test]
fn unique_items_count_down_from_now() {
    let mut table = ItemTable { kind: ITEM_UNIQUE as u8, values: [600, 0, 0, 0, 0, 0], ..ItemTable::default() };
    assert_eq!(prepare_award_item(&award(1), &table, &[], 1000, &mut quiet()).sockets[2], 600);
    table.values[ITEM_SOCKET_UNIQUE_REMAIN_TIME as usize] = 1;
    assert_eq!(prepare_award_item(&award(1), &table, &[], 1000, &mut quiet()).sockets[2], 1600);
}

#[test]
fn addon_type_items_without_damage_bonuses_get_generated_ones() {
    let table = ItemTable { addon_type: -1, ..ItemTable::default() };
    // Gaussian 0 -> skill damage 0; hit bonus = |(-8)+(-8)| ... scripted: 3 + 2 -> 5, then +4.
    let mut random = Scripted { integers: vec![3, 2, 4], gaussian: 0.0 };
    let mut stray = award(1);
    stray.attributes[4] = (APPLY_SKILL_DAMAGE_BONUS as u8, 0);
    let prepared = prepare_award_item(&stray, &table, &[], 0, &mut random);
    assert_eq!((prepared.attributes[0].kind, prepared.attributes[0].value), (APPLY_NORMAL_HIT_DAMAGE_BONUS as u8, 9));
    assert_eq!((prepared.attributes[1].kind, prepared.attributes[1].value), (APPLY_SKILL_DAMAGE_BONUS as u8, 0));
    assert_eq!(prepared.attributes[4].kind, 0, "duplicate damage bonus slots are cleared");

    // Large skill damage uses the second formula and is capped at 30.
    let mut random = Scripted { integers: vec![5], gaussian: 100.0 };
    let prepared = prepare_award_item(&award(1), &table, &[], 0, &mut random);
    assert_eq!((prepared.attributes[1].value, prepared.attributes[0].value), (30, -60 + 5));

    // An item that already has a bonus is left alone.
    let mut kept = award(1);
    kept.attributes[0] = (APPLY_SKILL_DAMAGE_BONUS as u8, 7);
    let prepared = prepare_award_item(&kept, &table, &[], 0, &mut quiet());
    assert_eq!((prepared.attributes[0].kind, prepared.attributes[0].value), (APPLY_SKILL_DAMAGE_BONUS as u8, 7));
}

#[test]
fn skill_books_of_unknown_skills_get_a_valid_random_skill() {
    let skill = |vnum: u32, kind: u8| SkillTable { vnum, kind, ..SkillTable::default() };
    let skills = [skill(10, 1), skill(20, 0), skill(30, 7), skill(40, 5)];
    let table = ItemTable::default();
    // Candidates are the skills 20 and 40; index 1 picks 40.
    let mut random = Scripted { integers: vec![1], gaussian: 0.0 };
    assert_eq!(prepare_award_item(&award(50300), &table, &skills, 0, &mut random).sockets[0], 40);
    // A known skill is kept.
    let known = ItemAward { sockets: [10, 0, 0], ..award(50300) };
    assert_eq!(prepare_award_item(&known, &table, &skills, 0, &mut quiet()).sockets[0], 10);
    // Other items are not touched.
    assert_eq!(prepare_award_item(&award(123), &table, &skills, 0, &mut quiet()).sockets[0], 0);
}

#[test]
fn timed_vnums_default_socket_two_to_the_proto_value() {
    let table = ItemTable { values: [86_400, 0, 0, 0, 0, 0], ..ItemTable::default() };
    assert_eq!(prepare_award_item(&award(72723), &table, &[], 0, &mut quiet()).sockets[2], 86_400);
    let preset = ItemAward { sockets: [0, 0, 5], ..award(72723) };
    assert_eq!(prepare_award_item(&preset, &table, &[], 0, &mut quiet()).sockets[2], 5);
}
