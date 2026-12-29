//! Unit tests of `src/game/src/experience.rs`; compiled into that module as its `tests` child.

use super::*;

#[test]
fn the_level_difference_scales_the_experience() {
    assert_eq!(level_delta_percent(20, 20), 100, "equal levels: the full experience");
    assert_eq!(level_delta_percent(20, 21), 100, "one level above the monster: still a hundred");
    assert_eq!(level_delta_percent(20, 22), 98);
    assert_eq!(level_delta_percent(20, 35), 1, "15 levels above the monster: a hundredth");
    assert_eq!(level_delta_percent(5, 60), 1, "a much weaker monster: a hundredth");
    assert_eq!(level_delta_percent(50, 20), 180, "a much stronger monster: at most 180 percent");
}

#[test]
fn a_kill_gives_at_most_a_tenth_of_a_level() {
    assert_eq!(experience_for_share(100, 20, 20, 0, 1_000_000), 100);
    assert_eq!(experience_for_share(100_000, 20, 20, 0, 300), 30, "a level of 300 experience: 30 at most");
    assert_eq!(experience_for_share(200, 5, 60, 0, 1_000_000), 2);
    assert_eq!(experience_for_share(100, 20, 20, 60, 1_000_000), 160, "bonuses add to the share");
    assert_eq!(experience_for_share(100, 20, 20, 60, 1_000), 100, "and the tenth of a level still holds");
}

#[test]
fn the_experience_is_shared_by_damage_with_a_bonus_for_the_hardest_hitter() {
    // 1000 experience: 200 bonus for the top, the other 800 by damage (75 percent and 25 percent).
    assert_eq!(split_by_damage(1_000, &[(1, 300), (2, 100)]), [(1, 800), (2, 200)]);
    assert_eq!(split_by_damage(500, &[(7, 40)]), [(7, 500)], "a lone fighter gets everything");
    assert!(split_by_damage::<u32>(500, &[]).is_empty());
    assert!(split_by_damage(500, &[(1, 0)]).is_empty(), "nobody hurt it");
}
