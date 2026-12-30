//! Unit tests of `src/game/src/map_instances.rs`; compiled into that module as its `tests` child.

use super::*;

const DUNGEON: i32 = 351;
const HERO: u32 = 900;
const FRIEND: u32 = 901;

fn registry() -> MapInstances {
    MapInstances::new([1, DUNGEON])
}

fn nobody() -> HashSet<i32> {
    HashSet::new()
}

#[test]
fn every_instance_of_a_map_gets_a_number_of_its_own() {
    let mut instances = registry();
    assert_eq!((instances.open(DUNGEON, 0), instances.open(DUNGEON, 0), instances.open(1, 0)), (Some(3_510_000), Some(3_510_001), Some(10_000)));
    assert_eq!((instances.count_of(DUNGEON), instances.count_of(1)), (2, 1));
}

#[test]
fn only_maps_of_this_core_are_copied_and_an_instance_is_not() {
    let mut instances = registry();
    let first = instances.open(DUNGEON, 0).unwrap();
    assert_eq!((instances.open(41, 0), instances.open(first, 0), instances.open(0, 0)), (None, None, None));
}

#[test]
fn numbers_go_round_and_skip_those_in_use() {
    let mut instances = registry();
    let first = instances.open(DUNGEON, 0).unwrap();
    // The first one is cleared away, the second one lives: its number is not given out again before all others.
    assert_eq!(instances.tick(EMPTY_INSTANCE_LIFETIME_MS, &nobody()), [first]);
    let second = instances.open(DUNGEON, EMPTY_INSTANCE_LIFETIME_MS).unwrap();
    assert_eq!(second, first + 1);
    for expected in 2..INSTANCES_PER_MAP {
        assert_eq!(instances.open(DUNGEON, 0), Some(first + expected));
    }
    assert_eq!(instances.open(DUNGEON, 0), Some(first), "round once");
    assert_eq!(instances.open(DUNGEON, 0), None, "every number is taken");
}

#[test]
fn only_who_was_let_in_arrives() {
    let mut instances = registry();
    let instance = instances.open(DUNGEON, 0).unwrap();
    assert!(!instances.arrive(instance, HERO, 0), "nobody sent the player there");
    assert!(instances.admit(instance, HERO) && instances.arrive(instance, HERO, 0));
    assert!(!instances.arrive(instance, FRIEND, 0));
    assert!(!instances.admit(instance + 1, HERO) && !instances.arrive(instance + 1, HERO, 0), "no such instance");
}

#[test]
fn a_number_that_is_used_again_does_not_let_the_old_players_in() {
    let mut instances = registry();
    let old = instances.open(DUNGEON, 0).unwrap();
    instances.admit(old, HERO);
    // The core starts again and counts from the beginning.
    let mut instances = registry();
    assert_eq!(instances.open(DUNGEON, 0), Some(old));
    assert!(!instances.arrive(old, HERO, 0));
}

#[test]
fn an_empty_instance_waits_five_minutes_and_somebody_inside_keeps_it() {
    let mut instances = registry();
    let instance = instances.open(DUNGEON, 1_000).unwrap();
    let occupied = HashSet::from([instance, 1]);
    assert!(instances.tick(1_000 + EMPTY_INSTANCE_LIFETIME_MS - 1, &nobody()).is_empty());
    assert!(instances.tick(5_000_000, &occupied).is_empty(), "somebody is in it, however long");
    // The waiting starts over when the last one leaves.
    assert!(instances.tick(5_000_100, &nobody()).is_empty());
    assert!(instances.tick(5_000_100 + EMPTY_INSTANCE_LIFETIME_MS - 1, &nobody()).is_empty());
    assert_eq!(instances.tick(5_000_100 + EMPTY_INSTANCE_LIFETIME_MS, &nobody()), [instance]);
    assert_eq!(instances.count_of(DUNGEON), 0);
    assert!(!instances.admit(instance, HERO));
}

#[test]
fn an_arrival_gets_the_whole_waiting_time_to_load() {
    let mut instances = registry();
    let instance = instances.open(DUNGEON, 0).unwrap();
    instances.admit(instance, HERO);
    let late = EMPTY_INSTANCE_LIFETIME_MS - 1;
    assert!(instances.arrive(instance, HERO, late));
    assert!(instances.tick(EMPTY_INSTANCE_LIFETIME_MS, &nobody()).is_empty());
    assert_eq!(instances.tick(late + EMPTY_INSTANCE_LIFETIME_MS, &nobody()), [instance]);
}

#[test]
fn the_clock_may_wrap_around_while_an_instance_waits() {
    let mut instances = registry();
    let instance = instances.open(DUNGEON, u32::MAX - 10).unwrap();
    assert!(instances.tick(5, &nobody()).is_empty());
    assert_eq!(instances.tick(EMPTY_INSTANCE_LIFETIME_MS, &nobody()), [instance]);
}

#[test]
fn a_place_in_an_instance_is_warped_to_in_that_instance() {
    let place = |map_index| WarpPlace::from(MapPlace { map_index, x: 5, y: 6 });
    assert_eq!(place(3_510_002), WarpPlace { x: 5, y: 6, instance: Some(3_510_002) });
    assert_eq!(place(DUNGEON), WarpPlace::shared(5, 6));
}
