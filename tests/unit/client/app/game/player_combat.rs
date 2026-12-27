//! Unit tests of `src/client/app/src/game/player_combat.rs`; compiled into that module as its `tests` child.

use super::*;

const COMBO: [ComboStep; 2] = [ComboStep { motion_name: 14, duration_seconds: 1.0, hit_time_seconds: Some(0.3), next_step_time_seconds: Some(0.6), carry_distance: 120.0 }, ComboStep { motion_name: 15, duration_seconds: 1.0, hit_time_seconds: None, next_step_time_seconds: None, carry_distance: 0.0 }];

fn wolf(x: f32) -> Opponent {
    Opponent { vid: 7, position: Vec2::new(x, 0.0), body_radius: 50.0, is_attackable: true, is_in_safe_zone: false }
}

fn situation(pursued: Option<Opponent>, attack_held: bool) -> CombatSituation<'static> {
    CombatSituation { position: Vec2::ZERO, facing_degrees: 0.0, attack_pace: 1.0, combo: &COMBO, pursued, attack_held, steered_facing_degrees: None, can_fight: true, is_riding: false, archer: None }
}

#[test]
fn the_character_walks_up_to_the_pursued_one_and_swings_once() {
    let mut combat = PlayerCombat::default();
    combat.pursue(7);
    // Too far: walk.
    let far = combat.advance(0.1, &situation(Some(wolf(900.0)), false));
    assert_eq!((far.walk_to, far.started, far.is_swinging), (Some(Vec2::new(900.0, 0.0)), None, false));
    // Within 150 cm of its rim: the first step of the combo, turned toward it (+x is 90 degrees).
    let near = combat.advance(0.1, &situation(Some(wolf(190.0)), false));
    assert_eq!(near.started, Some(StartedSwing { motion_name: 14, facing_degrees: 90.0 }));
    assert!(near.is_swinging && near.walk_to.is_none() && !near.connects);
    // The swing connects at its hit time, once.
    assert!(!combat.advance(0.2, &situation(Some(wolf(190.0)), false)).connects);
    assert!(combat.advance(0.15, &situation(Some(wolf(190.0)), false)).connects);
    assert!(!combat.advance(0.1, &situation(Some(wolf(190.0)), false)).connects);
    // One order is one swing: it ends with its motion and nothing follows.
    let over = combat.advance(0.6, &situation(Some(wolf(190.0)), false));
    assert_eq!((over.is_swinging, over.started, over.walk_to), (false, None, None));
}

#[test]
fn held_attacks_chain_the_combo_and_start_it_over() {
    let mut combat = PlayerCombat::default();
    assert_eq!(combat.advance(0.1, &situation(None, true)).started.map(|swing| swing.motion_name), Some(14));
    // Before the next step time nothing follows; after it the second step starts at once.
    assert_eq!(combat.advance(0.5, &situation(None, true)).started, None);
    assert_eq!(combat.advance(0.15, &situation(None, true)).started.map(|swing| swing.motion_name), Some(15));
    // The last step plays to its end (it connects after 40 % without a hit window), then the combo restarts.
    assert!(combat.advance(0.45, &situation(None, true)).connects);
    assert_eq!(combat.advance(0.5, &situation(None, true)).started, None);
    assert_eq!(combat.advance(0.1, &situation(None, true)).started.map(|swing| swing.motion_name), Some(14));
    // Letting go ends the fight with the running swing.
    assert!(combat.advance(0.5, &situation(None, false)).is_swinging);
    assert!(!combat.advance(0.6, &situation(None, false)).is_swinging);
}

#[test]
fn the_attack_speed_shortens_the_swing() {
    let mut combat = PlayerCombat::default();
    let fast = CombatSituation { attack_pace: 2.0, ..situation(None, true) };
    combat.advance(0.01, &fast);
    assert!(combat.advance(0.16, &fast).connects);
}

#[test]
fn the_dead_the_gone_and_other_orders_end_the_pursuit() {
    let mut combat = PlayerCombat::default();
    combat.pursue(7);
    // The pursued one died.
    let corpse = Opponent { is_attackable: false, ..wolf(900.0) };
    assert_eq!(combat.advance(0.1, &situation(Some(corpse), false)), CombatStep::default());
    assert_eq!(combat.pursued_vid(), None);
    // It left the sight.
    combat.pursue(7);
    assert_eq!(combat.advance(0.1, &situation(None, false)).walk_to, None);
    // The player walks somewhere else.
    combat.pursue(7);
    combat.stop_pursuing();
    assert_eq!(combat.advance(0.1, &situation(Some(wolf(900.0)), false)).walk_to, None);
    // A dead character does not fight.
    combat.pursue(7);
    let dead = CombatSituation { can_fight: false, ..situation(Some(wolf(100.0)), true) };
    assert_eq!(combat.advance(0.1, &dead), CombatStep::default());
    assert!(!combat.is_swinging() && combat.pursued_vid().is_none());
}

#[test]
fn without_a_combo_nothing_is_swung() {
    let mut combat = PlayerCombat::default();
    let unarmed = CombatSituation { combo: &[], ..situation(None, true) };
    assert_eq!(combat.advance(0.1, &unarmed), CombatStep::default());
}

#[test]
fn a_swing_connects_in_front_and_within_reach() {
    // Looking along +y (0 degrees).
    assert!(swing_connects(Vec2::ZERO, 0.0, MELEE_HIT_REACH, Vec2::new(0.0, 200.0), 0.0));
    assert!(swing_connects(Vec2::ZERO, 0.0, MELEE_HIT_REACH, Vec2::new(150.0, 20.0), 0.0), "to the side is still in the arc");
    assert!(!swing_connects(Vec2::ZERO, 0.0, MELEE_HIT_REACH, Vec2::new(0.0, -200.0), 0.0), "behind");
    assert!(!swing_connects(Vec2::ZERO, 0.0, MELEE_HIT_REACH, Vec2::new(0.0, 300.0), 0.0), "too far");
    assert!(swing_connects(Vec2::ZERO, 0.0, MELEE_HIT_REACH, Vec2::new(0.0, 300.0), 100.0), "a big body is reached earlier");
    assert!(swing_connects(Vec2::ZERO, 0.0, MELEE_HIT_REACH, Vec2::new(0.0, -30.0), 60.0), "standing inside the body");
    // The arc wraps around 0 / 360 degrees.
    assert!(swing_connects(Vec2::ZERO, 350.0, MELEE_HIT_REACH, Vec2::new(20.0, 200.0), 0.0));
}

#[test]
fn held_direction_keys_steer_the_swings_from_one_combo_step_to_the_next() {
    let mut combat = PlayerCombat::default();
    // No key held: the swing goes where the character looks.
    let first = combat.advance(0.0, &situation(None, true));
    assert_eq!(first.started.map(|started| started.facing_degrees), Some(0.0));
    // A key is pressed in the middle of the step: the character does not turn until the next step starts.
    let steered = CombatSituation { steered_facing_degrees: Some(90.0), ..situation(None, true) };
    let middle = combat.advance(0.1, &steered);
    assert!(middle.started.is_none() && middle.is_swinging);
    let next = (0..200).find_map(|_| combat.advance(0.01, &steered).started).expect("the combo goes on while attacks are held");
    assert_eq!(next.facing_degrees, 90.0);
}

#[test]
fn a_pursued_opponent_in_reach_wins_over_the_direction_keys() {
    let mut combat = PlayerCombat::default();
    combat.pursue(7);
    let steered = CombatSituation { steered_facing_degrees: Some(270.0), ..situation(Some(wolf(100.0)), false) };
    let started = combat.advance(0.0, &steered).started.expect("the opponent is in reach");
    assert_ne!(started.facing_degrees, 270.0);
}

#[test]
fn a_swing_turn_takes_the_shorter_way_round_and_ends_on_the_swing_direction() {
    let mut turn = SwingTurn::new(350.0, 30.0);
    assert_eq!(turn.facing_degrees(), 350.0);
    turn.advance(SWING_TURN_SECONDS * 0.5);
    // Half of the 40 degrees through 0, not half of the 320 degrees the other way.
    assert!((turn.facing_degrees() - 10.0).abs() < 0.001 && !turn.is_finished());
    turn.advance(SWING_TURN_SECONDS);
    assert!((turn.facing_degrees() - 30.0).abs() < 0.001 && turn.is_finished());
}

#[test]
fn a_swing_carries_the_character_forward_evenly_over_its_motion() {
    let mut combat = PlayerCombat::default();
    combat.pursue(7);
    // One swing at an opponent in reach, with no attack held: the motion plays to its end.
    assert!(combat.advance(0.0, &situation(Some(wolf(100.0)), false)).started.is_some());
    let quarter = combat.advance(0.25, &situation(None, false));
    assert!((quarter.carry_distance - 30.0).abs() < 0.001, "a quarter of the motion, a quarter of its 120 cm");
    // The frame that ends the motion carries only as far as the motion had left to go.
    let rest = combat.advance(5.0, &situation(None, false));
    assert!((rest.carry_distance - 90.0).abs() < 0.001 && !rest.is_swinging);
    assert_eq!(combat.advance(0.1, &situation(None, false)).carry_distance, 0.0, "nothing is swung any more");
}

#[test]
fn a_faster_attack_carries_the_character_sooner_but_no_further() {
    let mut combat = PlayerCombat::default();
    combat.pursue(7);
    let fast = |pursued| CombatSituation { attack_pace: 2.0, ..situation(pursued, false) };
    assert!(combat.advance(0.0, &fast(Some(wolf(100.0)))).started.is_some());
    let carried: f32 = (0..100).map(|_| combat.advance(0.01, &fast(None)).carry_distance).sum();
    assert!((carried - 120.0).abs() < 0.01);
}

#[test]
fn a_swing_carries_nobody_who_rides() {
    let mut fight = PlayerCombat::default();
    let riding = CombatSituation { is_riding: true, ..situation(None, true) };
    assert!(fight.advance(0.0, &riding).started.is_some());
    let carried: f32 = (0..50).map(|_| fight.advance(0.01, &riding).carry_distance).sum();
    assert!(fight.is_swinging());
    assert_eq!(carried, 0.0);
}

#[test]
fn a_riders_combo_goes_on_with_its_second_step() {
    let mut fight = PlayerCombat::default();
    let mut started = Vec::new();
    for _ in 0..400 {
        let riding = CombatSituation { is_riding: true, ..situation(None, true) };
        started.extend(fight.advance(0.05, &riding).started.map(|swing| swing.motion_name));
    }
    let steps: Vec<u16> = COMBO.iter().map(|step| step.motion_name).collect();
    let expected: Vec<u16> = steps.iter().chain(steps[1..].iter().cycle()).copied().take(started.len()).collect();
    assert!(started.len() > steps.len() * 2);
    assert_eq!(started, expected);
}

#[test]
fn short_weapons_reach_further_from_a_mount() {
    assert_eq!(swing_reach(Some(WeaponType::Dagger), false), MELEE_HIT_REACH);
    assert_eq!(swing_reach(Some(WeaponType::Dagger), true), MELEE_HIT_REACH + 160.0);
    assert_eq!(swing_reach(Some(WeaponType::Sword), true), MELEE_HIT_REACH);
    assert_eq!(swing_reach(None, true), MELEE_HIT_REACH);
}

/// The motion of a shot: the arrow leaves the string after 0.56 seconds, and nothing follows before its end.
const SHOT: [ComboStep; 1] = [ComboStep { motion_name: 14, duration_seconds: 1.0, hit_time_seconds: Some(0.56), next_step_time_seconds: Some(1.5), carry_distance: 0.0 }];

fn archer(selected: Option<Opponent>) -> ArcherSituation {
    ArcherSituation { reach_bonus: 0, has_arrows: true, is_in_safe_zone: false, selected }
}

fn with_bow(pursued: Option<Opponent>, attack_held: bool, archer: ArcherSituation) -> CombatSituation<'static> {
    CombatSituation { combo: &SHOT, archer: Some(archer), ..situation(pursued, attack_held) }
}

#[test]
fn an_archer_stops_at_the_reach_of_the_bow_aims_and_lets_one_arrow_go() {
    let mut combat = PlayerCombat::default();
    combat.pursue(7);
    let far = combat.advance(0.1, &with_bow(Some(wolf(2600.0)), false, archer(None)));
    assert_eq!((far.walk_to, far.started), (Some(Vec2::new(2600.0, 0.0)), None));
    let near = combat.advance(0.1, &with_bow(Some(wolf(2400.0)), false, archer(None)));
    assert_eq!((near.started, near.aims_at, near.walk_to), (Some(StartedSwing { motion_name: 14, facing_degrees: 90.0 }), Some(7), None));
    // The arrow leaves once, and nobody is hit by hand.
    let before = combat.advance(0.5, &with_bow(Some(wolf(2400.0)), false, archer(None)));
    assert_eq!((before.shoots_at, before.aims_at), (None, None));
    let release = combat.advance(0.1, &with_bow(Some(wolf(2400.0)), false, archer(None)));
    assert_eq!((release.shoots_at, release.connects), (Some(7), false));
    assert_eq!(combat.advance(0.1, &with_bow(Some(wolf(2400.0)), false, archer(None))).shoots_at, None);
    // One order is one arrow.
    let over = combat.advance(0.5, &with_bow(Some(wolf(2400.0)), false, archer(None)));
    assert_eq!((over.is_swinging, over.started), (false, None));
}

#[test]
fn the_held_attack_key_shoots_at_the_selected_one_as_fast_as_the_motion_plays() {
    let mut combat = PlayerCombat::default();
    let held = with_bow(None, true, archer(Some(wolf(1000.0))));
    let shots = (0..300).filter(|_| combat.advance(0.01, &held).shoots_at == Some(7)).count();
    assert_eq!(shots, 3, "one arrow a second");
    let mut combat = PlayerCombat::default();
    let fast = CombatSituation { attack_pace: 2.0, ..held };
    assert_eq!((0..300).filter(|_| combat.advance(0.01, &fast).shoots_at.is_some()).count(), 6, "twice the attack speed, twice the arrows");
}

#[test]
fn an_arrow_keeps_its_target_when_somebody_else_is_selected() {
    let mut combat = PlayerCombat::default();
    combat.advance(0.1, &with_bow(None, true, archer(Some(wolf(1000.0)))));
    let other = Opponent { vid: 8, ..wolf(-500.0) };
    assert_eq!(combat.advance(0.6, &with_bow(None, true, archer(Some(other)))).shoots_at, Some(7));
}

#[test]
fn the_attack_key_sends_an_archer_to_a_far_target_unless_the_direction_keys_lead_elsewhere() {
    let mut combat = PlayerCombat::default();
    let far = archer(Some(wolf(3000.0)));
    assert_eq!(combat.advance(0.1, &with_bow(None, true, far)).walk_to, Some(Vec2::new(3000.0, 0.0)));
    assert_eq!(combat.pursued_vid(), Some(7), "it is walked up to also after the key is let go");
    let mut combat = PlayerCombat::default();
    let steered = CombatSituation { steered_facing_degrees: Some(270.0), ..with_bow(None, true, far) };
    assert_eq!((combat.advance(0.1, &steered).walk_to, combat.pursued_vid()), (None, None));
}

#[test]
fn a_shot_that_cannot_be_is_refused_without_a_step_toward_the_target() {
    let mut combat = PlayerCombat::default();
    combat.pursue(7);
    let refused = combat.advance(0.1, &with_bow(Some(wolf(3000.0)), false, ArcherSituation { has_arrows: false, ..archer(None) }));
    assert_eq!(refused, CombatStep { refusal: Some(ShotRefusal::NoArrows), ..CombatStep::default() });
    assert_eq!(combat.pursued_vid(), None);
    // The attack key with nobody selected; and with somebody who is no opponent (an NPC), which means nothing.
    assert_eq!(combat.advance(0.1, &with_bow(None, true, archer(None))).refusal, Some(ShotRefusal::NeedsTarget));
    let villager = Opponent { is_attackable: false, ..wolf(100.0) };
    assert_eq!(combat.advance(0.1, &with_bow(None, true, archer(Some(villager)))), CombatStep::default());
}
