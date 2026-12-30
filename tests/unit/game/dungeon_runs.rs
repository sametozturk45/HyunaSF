//! Unit tests of `src/game/src/dungeon_runs.rs`; compiled into that module as its `tests` child.

use super::*;

const INSTANCE: i32 = 2_150_000;
const BOSS: u32 = 6191;

/// A visit of ten minutes that began at `start`.
fn run(is_test: bool, start: u32) -> DungeonRuns {
    let mut runs = DungeonRuns::default();
    runs.begin(INSTANCE, BOSS, is_test, 600, start);
    runs
}

fn out() -> Vec<DungeonStep> {
    vec![DungeonStep::SendEverybodyOut { instance: INSTANCE }]
}

#[test]
fn the_fall_of_the_boss_is_recorded_and_everybody_leaves_a_little_later() {
    let mut runs = run(false, 1_000);
    assert_eq!(runs.monster_fell(INSTANCE, 101, 50_000), [], "any other monster means nothing");
    assert_eq!(runs.monster_fell(INSTANCE + 1, BOSS, 50_000), [], "the same boss in another dungeon neither");
    let steps = runs.monster_fell(INSTANCE, BOSS, 91_999);
    assert_eq!(steps, [DungeonStep::RecordCompletion { instance: INSTANCE, boss_vnum: BOSS, seconds: 90 }, DungeonStep::Announce { instance: INSTANCE, notice: CLEARED_NOTICE }]);
    assert_eq!(runs.monster_fell(INSTANCE, BOSS, 92_000), [], "a second boss does not count");
    assert_eq!((runs.tick(91_999 + EXIT_DELAY_MS - 1), runs.tick(91_999 + EXIT_DELAY_MS)), (vec![], out()));
}

#[test]
fn a_test_run_leaves_no_record() {
    let mut runs = run(true, 0);
    assert_eq!(runs.monster_fell(INSTANCE, BOSS, 60_000), [DungeonStep::Announce { instance: INSTANCE, notice: TEST_CLEARED_NOTICE }]);
    assert_eq!((runs.tick(60_000 + TEST_EXIT_DELAY_MS - 1), runs.tick(60_000 + TEST_EXIT_DELAY_MS)), (vec![], out()));
}

#[test]
fn when_the_time_is_up_the_monsters_go_first() {
    let mut runs = run(false, 0);
    assert_eq!(runs.tick(599_999), []);
    assert_eq!(runs.tick(600_000), [DungeonStep::Announce { instance: INSTANCE, notice: TIME_UP_NOTICE }, DungeonStep::RemoveMonsters { instance: INSTANCE }]);
    assert_eq!(runs.monster_fell(INSTANCE, BOSS, 600_001), [], "too late");
    assert_eq!((runs.tick(609_999), runs.tick(610_000)), (vec![], out()));
}

#[test]
fn whoever_is_still_inside_is_sent_out_again() {
    let mut runs = run(true, 0);
    runs.monster_fell(INSTANCE, BOSS, 0);
    assert_eq!((runs.tick(5_000), runs.tick(9_999), runs.tick(10_000)), (out(), vec![], out()));
    runs.forget(INSTANCE);
    assert_eq!((runs.tick(20_000), runs.run_in(INSTANCE)), (vec![], None));
}

#[test]
fn a_clock_that_starts_over_does_not_end_a_visit() {
    let mut runs = run(false, u32::MAX - 1_000);
    assert_eq!(runs.tick(500), []);
    assert_eq!(runs.monster_fell(INSTANCE, BOSS, 8_999)[0], DungeonStep::RecordCompletion { instance: INSTANCE, boss_vnum: BOSS, seconds: 10 });
}
