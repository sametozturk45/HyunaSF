//! Unit tests of `src/game/src/vitals.rs`; compiled into that module as its `tests` child.

use super::*;

impl Vitals {
    /// Lets tests move the moment of death into the past.
    pub fn died_at_for_tests(&self) -> std::sync::MutexGuard<'_, Option<Instant>> {
        self.died_at.lock().expect("vitals poisoned")
    }
}

#[test]
fn damage_lowers_the_hit_points_and_zero_means_death() {
    let vitals = Vitals::new(100, 100);
    assert_eq!(vitals.take_damage(30), Some(VitalsHit { hit_points: 70, killed: false }));
    assert_eq!(vitals.take_damage(500), Some(VitalsHit { hit_points: 0, killed: true }));
    assert!(vitals.is_dead());
    assert_eq!(vitals.take_damage(1), None, "the dead take no more damage");
}

#[test]
fn recovery_stops_at_the_maximum_and_does_not_raise_the_dead() {
    let vitals = Vitals::new(90, 100);
    assert_eq!(vitals.recover(30), 10);
    assert_eq!(vitals.recover(30), 0);
    vitals.take_damage(1_000);
    assert_eq!(vitals.recover(50), 0);
}

#[test]
fn reviving_gives_the_asked_hit_points() {
    let vitals = Vitals::new(10, 100);
    vitals.take_damage(10);
    vitals.revive(100, Duration::from_secs(60));
    assert_eq!(vitals.snapshot(), VitalsSnapshot { hit_points: 100, max_hit_points: 100, dead: false });
    // Protected: nothing hurts it.
    assert!(vitals.is_protected());
    assert_eq!(vitals.take_damage(50), None);
    assert_eq!(vitals.snapshot().hit_points, 100);
    // Without protection it is mortal again at once.
    vitals.revive(100, Duration::ZERO);
    assert!(!vitals.is_protected());
    assert!(vitals.take_damage(50).is_some());
}

#[test]
fn a_protection_that_is_given_up_ends_at_once() {
    let vitals = Vitals::new(10, 100);
    assert!(!vitals.end_protection(), "there was none");
    vitals.take_damage(10);
    vitals.revive(100, Duration::from_secs(60));
    assert!(vitals.end_protection());
    assert!(!vitals.is_protected());
    assert!(vitals.take_damage(50).is_some());
    assert!(!vitals.end_protection(), "it is given up once");
}
