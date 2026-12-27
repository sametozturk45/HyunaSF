//! Unit tests of `src/game/src/mob_ai.rs`; compiled into that module as its `tests` child.

use super::*;
use crate::vitals::Vitals;
use std::sync::Arc;

fn player(vid: u32, map_index: i32, x: i32, y: i32, dead: bool) -> PlayerSnapshot {
    let vitals = Arc::new(Vitals::new(100, 100));
    if dead {
        vitals.take_damage(1_000);
    }
    PlayerSnapshot { vid, map_index, x, y, walk: None, vitals, defender: crate::combat::DefenderProfile::new(0, 0), is_hidden: false }
}

#[test]
fn the_nearest_living_player_in_sight_on_the_same_map_is_chosen() {
    let players = [player(1, 1, 900, 0, false), player(2, 1, 300, 0, false), player(3, 1, 100, 0, true), player(4, 2, 50, 0, false)];
    assert_eq!(nearest_target(1, (0, 0), 1_000, &players).map(|player| player.vid), Some(2));
    assert_eq!(nearest_target(1, (0, 0), 200, &players).map(|player| player.vid), None, "everybody alive is out of sight");
}

#[test]
fn a_hidden_player_is_not_noticed() {
    let camouflaged = PlayerSnapshot { is_hidden: true, ..player(1, 1, 100, 0, false) };
    let revived = player(2, 1, 200, 0, true);
    revived.vitals.revive(100, std::time::Duration::from_secs(60));
    let players = [camouflaged, revived, player(3, 1, 300, 0, false)];
    assert_eq!(nearest_target(1, (0, 0), 1_000, &players).map(|player| player.vid), Some(3), "the nearer ones are hidden");
    assert!(nearest_target(1, (0, 0), 1_000, &players[..2]).is_none());
}

#[test]
fn running_stops_short_of_the_target_and_never_overshoots_a_step() {
    assert_eq!(approach_point((0, 0), (1_000, 0), 100.0, 600.0), (600, 0));
    assert_eq!(approach_point((0, 0), (300, 0), 100.0, 600.0), (200, 0));
    assert_eq!(approach_point((0, 0), (90, 0), 100.0, 600.0), (0, 0), "already close enough");
}

#[test]
fn faster_monsters_strike_more_often_with_a_floor() {
    assert_eq!(attack_interval_ms(100, 0), 2_000);
    assert_eq!(attack_interval_ms(200, 0), 1_000);
    assert_eq!(attack_interval_ms(1_000, 0), MINIMUM_ATTACK_INTERVAL_MS);
    assert_eq!(attack_interval_ms(200, 1_800), 1_800, "never faster than the attack motion");
    assert!(attack_interval_ms(0, 0) > 0);
}

#[test]
fn facing_follows_the_map_axes() {
    assert_eq!(facing_degrees((0, 0), (0, 10)), 0, "+y is 0");
    assert_eq!(facing_degrees((0, 0), (10, 0)), 90, "+x is 90");
    assert_eq!(facing_degrees((0, 0), (0, -10)), 180);
    assert_eq!(facing_degrees((0, 0), (-10, 0)), 270);
}
