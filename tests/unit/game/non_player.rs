//! Unit tests of `src/game/src/non_player.rs`; compiled into that module as its `tests` child.

use super::*;
use crate::mob_test_support::{catalog, mob};
use crate::vitals::Vitals;
use std::sync::Arc;

fn planned(vnum: u32, x: i32, y: i32, home: SpawnArea, aggressive: bool) -> PlannedSpawn {
    PlannedSpawn { vnum, x, y, facing_degrees: 0, home, aggressive, respawn_seconds: 0, group_slot: None, group_order: 0, rule: std::sync::Arc::new(crate::spawn_rules::SpawnRule { kind: crate::spawn_rules::SpawnKind::Monster, aggressive, area: home, facing_degrees: None, respawn_seconds: 0, percent: 100, count: 1, vnum }) }
}

fn area(min: i32, max: i32) -> SpawnArea {
    SpawnArea { min_x: min, min_y: min, max_x: max, max_y: max }
}

fn player(vid: u32, x: i32, y: i32) -> PlayerSnapshot {
    PlayerSnapshot { vid, map_index: 1, x, y, walk: None, vitals: Arc::new(Vitals::new(1_000, 1_000)), defender: crate::combat::DefenderProfile::new(0, 0), is_hidden: false }
}

fn wolf_table() -> MobTable {
    let mut wolf = mob(101, 0, 100);
    wolf.max_hp = 100;
    wolf.attack_range = 150;
    wolf.aggressive_sight = 2_000;
    wolf
}

#[test]
fn only_monsters_wander_rarely_and_stay_in_their_territory() {
    let table = catalog();
    let mut random = fastrand::Rng::with_seed(5);
    let mut monster = NonPlayer::new(1, 1, &planned(101, 1_000, 1_000, area(500, 1_500), false), &table[&101], MobMotion::default(), 0, &mut random);
    let mut npc = NonPlayer::new(2, 1, &planned(20300, 1_000, 1_000, area(1_000, 1_000), false), &table[&20300], MobMotion::default(), 0, &mut random);
    assert_eq!(npc.plan_wander(1_000_000, None, &mut random), None, "NPCs stand still");
    assert_eq!(monster.plan_wander(0, None, &mut random), None, "the first idle beat is not due");
    let (mut now, mut walks) = (10_000, 0);
    for _ in 0..700 {
        if let Some(step) = monster.plan_wander(now, None, &mut random) {
            walks += 1;
            assert!((500 - TERRITORY_MARGIN_UNITS..=1_500 + TERRITORY_MARGIN_UNITS).contains(&step.x), "{step:?}");
                        }
        now += 6_000;
    }
    // One beat in seven (every beat is due: the clock jumps six seconds each round).
    assert!((60..=140).contains(&walks), "{walks} walks in 700 beats");
}

#[test]
fn the_position_follows_the_walk_in_real_time() {
    let mut random = fastrand::Rng::with_seed(6);
    let mut monster = NonPlayer::new(1, 1, &planned(101, 0, 0, area(0, 10_000), false), &wolf_table(), MobMotion::default(), 0, &mut random);
    let step = monster.begin_walk(1_000, (300, 0));
    assert_eq!(step.duration_ms, 1_000, "300 units at 300 per second");
    assert_eq!(monster.current_position(1_000), (0, 0));
    assert_eq!(monster.current_position(1_500), (150, 0), "half way after half the time");
    assert_eq!(monster.current_position(5_000), (300, 0));
}

#[test]
fn an_aggressive_monster_spots_a_player_runs_to_it_and_strikes() {
    let mut random = fastrand::Rng::with_seed(7);
    let mut wolf = NonPlayer::new(1, 1, &planned(101, 0, 0, area(-5_000, 5_000), true), &wolf_table(), MobMotion::default(), 0, &mut random);
    let players = [player(9, 1_000, 0)];
    let Some(MobAction::Walk(step)) = wolf.think(1_000, &players, None, &mut random) else { panic!("it should run") };
    assert!(step.x > 800 && step.x < 1_000, "it stops short of the player: {step:?}");
    assert_eq!(wolf.take_found_target(), Some(9), "its group is to be told");
    assert_eq!(wolf.take_found_target(), None);
    // While it runs nothing new is decided; when it arrived it strikes.
    assert_eq!(wolf.think(1_100, &players, None, &mut random), None);
    let arrival = 1_000 + step.duration_ms + 10;
    assert_eq!(wolf.think(arrival, &players, None, &mut random), Some(MobAction::Strike { victim: 9 }));
    assert_eq!(wolf.think(arrival + 100, &players, None, &mut random), None, "the next strike has to wait");
}

#[test]
fn a_monster_does_not_notice_a_camouflaged_player_but_goes_on_chasing_one() {
    let mut random = fastrand::Rng::with_seed(7);
    let mut wolf = NonPlayer::new(1, 1, &planned(101, 0, 0, area(-5_000, 5_000), true), &wolf_table(), MobMotion::default(), 0, &mut random);
    let players = [PlayerSnapshot { is_hidden: true, ..player(9, 100, 0) }];
    wolf.think(1_000, &players, None, &mut random);
    assert_eq!(wolf.target, None, "it looks around and sees nobody");
    wolf.set_target(9);
    assert_eq!(wolf.think(1_100, &players, None, &mut random), Some(MobAction::Strike { victim: 9 }), "the camouflage came too late");
}

#[test]
fn a_running_monster_aims_again_when_the_target_moves_away() {
    let mut random = fastrand::Rng::with_seed(8);
    let mut wolf = NonPlayer::new(1, 1, &planned(101, 0, 0, area(-5_000, 5_000), true), &wolf_table(), MobMotion::default(), 0, &mut random);
    assert!(matches!(wolf.think(1_000, &[player(9, 1_000, 0)], None, &mut random), Some(MobAction::Walk(_))));
    // The player runs far away from where the wolf aims.
    let Some(MobAction::Walk(step)) = wolf.think(1_600, &[player(9, 1_000, 1_500)], None, &mut random) else { panic!("it aims again") };
    assert!(step.y > 0, "{step:?}");
}

#[test]
fn a_monster_gives_up_a_far_target_or_one_that_stays_dead_and_does_not_go_home() {
    let mut random = fastrand::Rng::with_seed(9);
    let mut wolf = NonPlayer::new(1, 1, &planned(101, 0, 0, area(-5_000, 5_000), true), &wolf_table(), MobMotion::default(), 0, &mut random);
    let dead = player(9, 500, 0);
    dead.vitals.take_damage(10_000);
    wolf.set_target(9);
    assert_eq!(wolf.think(1_000, std::slice::from_ref(&dead), None, &mut random), None, "it waits for the dead");
    // Still waiting after a while, and gone after too long.
    assert_eq!(wolf.target, Some(9));
    assert_eq!(wolf.think(1_000 + TARGET_MEMORY_MS + 1, std::slice::from_ref(&dead), None, &mut random), None);
    assert_eq!(wolf.target, None, "given up");
    wolf.set_target(8);
    assert_eq!(wolf.think(2_000, &[player(8, 9_000, 0)], None, &mut random), None, "too far, the leash breaks");
    // Nothing sends it back: its position stays where it stands.
    assert_eq!(wolf.current_position(3_000), (0, 0));
}

#[test]
fn peaceful_monsters_do_not_look_for_a_fight() {
    let mut random = fastrand::Rng::with_seed(10);
    let mut wolf = NonPlayer::new(1, 1, &planned(101, 0, 0, area(-5_000, 5_000), false), &wolf_table(), MobMotion::default(), 0, &mut random);
    assert_eq!(wolf.think(1_000, &[player(9, 100, 0)], None, &mut random), None);
    wolf.set_target(9);
    assert_eq!(wolf.think(1_100, &[player(9, 100, 0)], None, &mut random), Some(MobAction::Strike { victim: 9 }));
}

#[test]
fn a_group_member_that_strayed_goes_back_to_its_leader_at_its_next_idle_beat() {
    let mut random = fastrand::Rng::with_seed(13);
    let mut member = NonPlayer::new(1, 1, &planned(101, 0, 0, area(-9_000, 9_000), false), &wolf_table(), MobMotion::default(), 0, &mut random);
    // Within 1000 units of the leader it does not follow (it only wanders now and then).
    let mut now = 10_000;
    let near = (500, 0);
    for _ in 0..50 {
        if let Some(step) = member.plan_wander(now, Some(near), &mut random) {
            assert!(step.x.abs() <= 700 + 1 && step.y.abs() <= 700 + 1, "a plain wander: {step:?}");
            break;
        }
        now += 6_000;
    }
    // Far away from it: it walks back at once and stops 150 to 400 units short of it.
    let mut far = NonPlayer::new(2, 1, &planned(101, 0, 0, area(-9_000, 9_000), false), &wolf_table(), MobMotion::default(), 0, &mut random);
    let step = far.plan_wander(10_000, Some((4_000, 0)), &mut random).expect("it follows the leader");
    assert!((3_600..=3_850).contains(&step.x) && step.y.abs() <= 1, "{step:?}");
}

/// A wolf at (`x`, 0) that spawned at the origin and has the player 9 as its target.
fn chasing_wolf(x: i32, last_hit_at_ms: u32, random: &mut fastrand::Rng) -> NonPlayer {
    let mut wolf = NonPlayer::new(1, 1, &planned(101, 0, 0, area(-20_000, 20_000), true), &wolf_table(), MobMotion::default(), 0, random);
    wolf.x = x;
    wolf.last_hit_at_ms = last_hit_at_ms;
    wolf.set_target(9);
    wolf
}

#[test]
fn a_monster_far_from_where_it_was_last_hit_gives_up_and_walks_back() {
    let mut random = fastrand::Rng::with_seed(20);
    // 6000 units from the place of the last hit (the spawn place), 2000 behind the player, not hit for 20 seconds.
    let mut wolf = chasing_wolf(6_000, 0, &mut random);
    let players = [player(9, 8_000, 0)];
    let Some(MobAction::Walk(step)) = wolf.think(20_000, &players, None, &mut random) else { panic!("it walks back") };
    assert_eq!((step.x, step.y), (0, 0), "to the place of the last hit");
    assert_eq!(wolf.target, None, "the player is forgotten");
    assert_eq!(wolf.take_returned(), Some((0, 0)), "its group is told");
    assert_eq!(wolf.take_returned(), None);
}

#[test]
fn a_monster_keeps_chasing_while_it_is_near_or_was_hit_recently() {
    let mut random = fastrand::Rng::with_seed(21);
    let players = [player(9, 5_500, 0)];
    // Only 4000 from the place of the last hit: chases on.
    let mut near = chasing_wolf(4_000, 0, &mut random);
    assert!(matches!(near.think(20_000, &players, None, &mut random), Some(MobAction::Walk(step)) if step.x > 4_000));
    assert_eq!(near.target, Some(9));
    // Far, but hit five seconds ago: chases on.
    let mut recent = chasing_wolf(6_000, 15_000, &mut random);
    assert!(matches!(recent.think(20_000, &[player(9, 7_500, 0)], None, &mut random), Some(MobAction::Walk(step)) if step.x > 6_000));
    // A group mate does not decide to return by itself: only the leader does.
    let mut mate = chasing_wolf(6_000, 0, &mut random);
    assert!(matches!(mate.think(20_000, &[player(9, 7_500, 0)], Some((6_500, 0)), &mut random), Some(MobAction::Walk(step)) if step.x > 6_000));
}

#[test]
fn a_monster_more_than_8000_units_from_its_spawn_goes_home_even_when_it_was_just_hit() {
    let mut random = fastrand::Rng::with_seed(22);
    let mut wolf = chasing_wolf(9_000, 19_900, &mut random);
    wolf.note_hit(20_000);
    let Some(MobAction::Walk(step)) = wolf.think(20_000, &[player(9, 10_500, 0)], Some((9_500, 0)), &mut random) else { panic!("it walks home") };
    assert_eq!((step.x, step.y), (0, 0), "to its spawn place");
}

#[test]
fn an_npc_without_an_empire_belongs_to_the_empire_of_its_map() {
    let table = catalog();
    let mut random = fastrand::Rng::with_seed(5);
    let mut empire_on = |vnum: u32, map_index: i32| NonPlayer::new(1, map_index, &planned(vnum, 0, 0, area(0, 0), false), &table[&vnum], MobMotion::default(), 0, &mut random).empire;
    assert_eq!([1, 21, 41, 61].map(|map| empire_on(20300, map)), [1, 2, 3, 0], "the first villages, then neutral ground");
    assert_eq!(empire_on(101, 41), 0, "a monster belongs to nobody");
}

#[test]
fn a_monster_defends_itself_with_the_resistances_of_its_table() {
    use hyunasf_protocol::generated::constants::{WEAPON_CLAW, WEAPON_DAGGER, WEAPON_SWORD};
    let mut table = wolf_table();
    table.resists = [1, 2, 25, 4, 5, 6, 7, 8, 9, 10, 11];
    table.immune_flag = IMMUNE_STUN | IMMUNE_REFLECT;
    let monster = |battle_type: u32| {
        let mut table = table.clone();
        table.battle_type = battle_type as u8;
        NonPlayer::new(1, 1, &planned(101, 0, 0, area(0, 10_000), false), &table, MobMotion::default(), 0, &mut fastrand::Rng::with_seed(1))
    };
    let defender = monster(0).defender_profile();
    assert_eq!([WEAPON_SWORD, WEAPON_DAGGER, WEAPON_CLAW].map(|kind| defender.weapon_resists.against(Some(kind as u8))), [1, 25, 25], "a claw counts as a dagger");
    assert_eq!((defender.weapon_resists.bow, defender.magic_resist_percent), (6, 9));
    assert_eq!([crate::combat::ELEMENT_ELECTRICITY, crate::combat::ELEMENT_FIRE, crate::combat::ELEMENT_WIND].map(|element| defender.element_resists.0[element]), [8, 7, 10]);
    assert!(defender.is_stun_immune && monster(0).attacker_profile().resists_reflection);
    assert_eq!([0, BATTLE_TYPE_RANGE, BATTLE_TYPE_MAGIC].map(|kind| monster(kind).strike_kind()), [StrikeKind::Melee, StrikeKind::Range, StrikeKind::Magic]);
}

#[test]
fn a_monster_of_the_element_table_brings_its_elements_to_both_sides_of_a_fight() {
    let mut table = wolf_table();
    table.resists = [0, 0, 0, 0, 0, 0, 7, 8, 0, 10, 0];
    let mut monster = NonPlayer::new(1, 1, &planned(101, 0, 0, area(0, 10_000), false), &table, MobMotion::default(), 0, &mut fastrand::Rng::with_seed(1));
    assert_eq!(monster.attacker_profile().mob_elements, ElementPercents::default());
    let elements = MobElements { powers: ElementPercents([0, 0, 50, 0, 0, 0]), resists: ElementPercents([0, 0, -30, 0, 0, 0]) };
    monster.elements = Some(elements);
    assert_eq!(monster.attacker_profile().mob_elements, elements.powers);
    let defender = monster.defender_profile();
    assert_eq!((defender.mob_elements, defender.element_resists), (elements.powers, elements.resists), "the resistances of the monster table do not count then");
}

#[test]
fn the_target_window_is_told_the_elements_of_a_monster() {
    let mut monster = NonPlayer::new(1, 1, &planned(101, 0, 0, area(0, 10_000), false), &wolf_table(), MobMotion::default(), 0, &mut fastrand::Rng::with_seed(1));
    let shown_elements = |monster: &NonPlayer| Target::decode(&mut &monster.target_packet()[..]).unwrap().elements;
    assert_eq!(shown_elements(&monster), [0; 6], "a monster without an element");
    monster.elements = Some(MobElements { powers: ElementPercents([0, 0, 50, 0, 0, 0]), resists: ElementPercents([0, 0, -30, 0, 0, 0]) });
    assert_eq!(shown_elements(&monster), [0, 0, 50, 0, 0, 0], "the powers, not the resistances");
    monster.elements = Some(MobElements { powers: ElementPercents([-5, 0, 0, 0, 0, 300]), resists: ElementPercents::default() });
    assert_eq!(shown_elements(&monster), [0, 0, 0, 0, 0, 100], "kept within a percentage");
}

#[test]
fn a_slowed_monster_walks_slower_until_it_is_over() {
    let mut random = fastrand::Rng::with_seed(6);
    let mut monster = NonPlayer::new(1, 1, &planned(101, 0, 0, area(0, 10_000), false), &wolf_table(), MobMotion::default(), 0, &mut random);
    assert!(monster.catch_ailment(Ailment::Slow { seconds: 20 }, 9, 1_000).is_some());
    assert!(monster.catch_ailment(Ailment::Slow { seconds: 20 }, 9, 1_000).is_none(), "it is slow already");
    assert!(monster.defender_profile().is_slowed);
    assert_eq!(monster.begin_walk(1_000, (300, 0)).duration_ms, 1_300, "speed 70 instead of 100");
    assert_eq!(CharacterUpdate::decode(&mut &monster.update_packet()[..]).unwrap().moving_speed, 70);
    assert!(monster.take_ended_ailments(21_000));
    assert_eq!(monster.begin_walk(21_000, (0, 0)).duration_ms, 1_000);
}

#[test]
fn the_table_says_which_ailments_a_monster_resists() {
    let mut table = wolf_table();
    (table.max_hp, table.immune_flag, table.resists[MOB_RESIST_POISON as usize]) = (1_000, IMMUNE_SLOW, 50);
    let mut monster = NonPlayer::new(1, 1, &planned(101, 0, 0, area(0, 10_000), false), &table, MobMotion::default(), 0, &mut fastrand::Rng::with_seed(6));
    assert!(monster.defender_profile().is_slow_immune && !monster.defender_profile().had_venom);
    monster.catch_ailment(Ailment::Bleeding, 9, 0).unwrap();
    assert_eq!(monster.take_throbs(0)[0].damage, 30, "(80 - 50) thousandths");
    assert!(monster.defender_profile().had_venom);
}
