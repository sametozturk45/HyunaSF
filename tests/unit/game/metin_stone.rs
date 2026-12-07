//! Unit tests of `src/game/src/metin_stone.rs`; compiled into that module as its `tests` child.

use super::*;

#[test]
fn stages_start_one_by_one_as_the_health_falls() {
    let mut reached = 0;
    let mut started = Vec::new();
    for percent in [100, 95, 85, 75, 65, 55, 45, 35, 25, 15, 5] {
        if let Some(stage) = next_stage(percent, reached) {
            reached = stage.level;
            started.push(stage.percent);
        }
    }
    assert_eq!(started, [90, 80, 70, 60, 50, 40, 30, 20, 10]);
}

#[test]
fn a_stage_starts_only_once_and_skipped_stages_are_not_made_up() {
    // A big hit: from full health straight to 25 percent starts the 30 percent stage only.
    let stage = next_stage(25, 0).expect("the 30 percent stage");
    assert_eq!((stage.percent, stage.radii.len()), (30, 3));
    assert_eq!(next_stage(25, stage.level), None);
    assert_eq!(next_stage(24, stage.level), None, "the 40 to 90 percent stages were skipped for good");
    assert_eq!(next_stage(9, stage.level).map(|stage| stage.percent), Some(10));
    assert_eq!(next_stage(9, 10), None, "after the deepest stage nothing is left");
}
