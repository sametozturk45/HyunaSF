//! Unit tests of `src/game/src/natural_recovery.rs`; compiled into that module as its `tests` child.

use super::*;

fn recoverer(job: CharacterJob, skill_group: u8) -> Recoverer {
    // 422 / 200 = 2, 422 / 100 = 4, 422 * 2 / 100 = 8, 422 * 3 / 100 = 12: every division leaves something behind.
    Recoverer { job, skill_group, max_spell_points: 422, has_full_hit_points: true, regeneration_percent: 0 }
}

fn by_activity(recoverer: &Recoverer) -> [i64; 3] {
    [Activity::Attacking, Activity::Moving, Activity::Resting].map(|activity| spell_points(recoverer, activity))
}

#[test]
fn those_who_live_by_magic_get_more_spell_points_back() {
    for (job, skill_group) in [(CharacterJob::Shaman, 0), (CharacterJob::Shaman, 1), (CharacterJob::Shaman, 2), (CharacterJob::Sura, 2)] {
        assert_eq!(by_activity(&recoverer(job, skill_group)), [6, 11, 22], "{job:?} of group {skill_group}");
    }
    for (job, skill_group) in [(CharacterJob::Sura, 0), (CharacterJob::Sura, 1), (CharacterJob::Warrior, 2), (CharacterJob::Assassin, 2), (CharacterJob::Wolfman, 1)] {
        assert_eq!(by_activity(&recoverer(job, skill_group)), [4, 6, 13], "{job:?} of group {skill_group}");
    }
}

#[test]
fn a_wounded_fighter_rests_no_better_than_it_walks_and_a_wounded_shaman_does() {
    let wounded = |job| Recoverer { has_full_hit_points: false, ..recoverer(job, 1) };
    assert_eq!(by_activity(&wounded(CharacterJob::Warrior)), [4, 6, 6]);
    assert_eq!(by_activity(&wounded(CharacterJob::Shaman)), [6, 11, 22]);
}

#[test]
fn the_regeneration_bonus_is_a_percentage_of_the_whole_amount() {
    let worn = Recoverer { regeneration_percent: 50, ..recoverer(CharacterJob::Sura, 2) };
    // 6 + 3, 11 + 5 (5.5), 22 + 11.
    assert_eq!(by_activity(&worn), [9, 16, 33]);
}

#[test]
fn an_attack_counts_for_three_seconds_and_outweighs_a_step() {
    let start = Instant::now();
    let after = |milliseconds| start + Duration::from_millis(milliseconds);
    let mut clock = ActivityClock::default();
    assert_eq!(clock.activity(start, None), Activity::Resting);
    clock.attacked(start);
    clock.moved(after(1_000), Duration::ZERO);
    assert_eq!(clock.activity(after(2_999), None), Activity::Attacking);
    assert_eq!(clock.activity(after(3_000), None), Activity::Moving);
    assert_eq!(clock.activity(after(3_999), None), Activity::Moving);
    assert_eq!(clock.activity(after(4_000), None), Activity::Resting);
}

#[test]
fn a_walk_counts_until_it_ends_or_the_character_stops() {
    let start = Instant::now();
    let after = |seconds| start + Duration::from_secs(seconds);
    let mut clock = ActivityClock::default();
    clock.moved(start, Duration::from_secs(10));
    assert_eq!(clock.activity(after(12), None), Activity::Moving);
    assert_eq!(clock.activity(after(13), None), Activity::Resting);
    clock.stopped(after(2));
    assert_eq!(clock.activity(after(4), None), Activity::Moving);
    assert_eq!(clock.activity(after(5), None), Activity::Resting);
}

#[test]
fn being_struck_counts_as_a_step() {
    let clock = ActivityClock::default();
    let now = Instant::now();
    assert_eq!(clock.activity(now, Some(Duration::from_millis(2_999))), Activity::Moving);
    assert_eq!(clock.activity(now, Some(Duration::from_secs(3))), Activity::Resting);
}

#[test]
fn hit_points_come_back_faster_at_rest_than_in_motion() {
    // 1025 / 100 = 10, 1025 * 5 / 100 = 51.
    assert_eq!([Activity::Attacking, Activity::Moving, Activity::Resting].map(|activity| hit_points(1_025, 0, activity)), [25, 25, 66]);
    // Half of it more: 25 + 12 (12.5), 66 + 33.
    assert_eq!([Activity::Moving, Activity::Resting].map(|activity| hit_points(1_025, 50, activity)), [37, 99]);
}
