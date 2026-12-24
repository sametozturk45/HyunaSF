//! Unit tests of `src/client/app/src/game/archery.rs`; compiled into that module as its `tests` child.

use super::*;
use glam::Vec2;

const ARCHER: ArcherSituation = ArcherSituation { reach_bonus: 0, has_arrows: true, is_in_safe_zone: false, selected: None };
const WOLF: Opponent = Opponent { vid: 7, position: Vec2::ZERO, body_radius: 50.0, is_attackable: true, is_in_safe_zone: false };

#[test]
fn a_bow_aims_from_2400_to_the_rim_but_never_from_beyond_the_reach_of_the_server() {
    assert_eq!(ARCHER.engage_distance(50.0), 2450.0);
    assert_eq!(ARCHER.engage_distance(250.0), 2500.0);
    // A point of reach is one centimetre for aiming, as in the old client, and a metre for the server.
    let far_reaching = ArcherSituation { reach_bonus: 10, ..ARCHER };
    assert_eq!((far_reaching.engage_distance(50.0), far_reaching.engage_distance(250.0)), (2460.0, 2660.0));
}

#[test]
fn a_shot_needs_arrows_and_both_outside_the_safe_zone() {
    assert_eq!(ARCHER.check_shot(&WOLF), Ok(()));
    let sheltered_wolf = Opponent { is_in_safe_zone: true, ..WOLF };
    assert_eq!(ARCHER.check_shot(&sheltered_wolf), Err(ShotRefusal::TargetInSafeZone));
    let sheltered_archer = ArcherSituation { is_in_safe_zone: true, ..ARCHER };
    assert_eq!(sheltered_archer.check_shot(&sheltered_wolf), Err(ShotRefusal::InSafeZone));
    assert_eq!(ArcherSituation { has_arrows: false, ..sheltered_archer }.check_shot(&WOLF), Err(ShotRefusal::NoArrows));
}

#[test]
fn the_same_refusal_is_told_again_only_after_a_while() {
    let mut teller = RefusalTeller::default();
    assert!(teller.is_worth_telling(ShotRefusal::NoArrows, 10.0));
    assert!(!teller.is_worth_telling(ShotRefusal::NoArrows, 12.9));
    assert!(teller.is_worth_telling(ShotRefusal::NeedsTarget, 12.9), "another reason is news");
    assert!(teller.is_worth_telling(ShotRefusal::NeedsTarget, 16.0));
}
