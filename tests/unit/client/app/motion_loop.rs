//! Unit tests of `src/client/app/src/motion_loop.rs`; compiled into that module as its `tests` child.

use super::*;

/// The part from 1.0 to 1.5 seconds, three times.
fn three_passes() -> MotionLoop {
    MotionLoop::new(1.0, 1.5, 3)
}

#[test]
fn the_repeated_part_shows_again_and_the_rest_follows() {
    let motion_loop = three_passes();
    assert_eq!([0.5, 1.5, 1.75, 2.25, 2.5, 3.0].map(|elapsed| motion_loop.clip_seconds(elapsed)), [0.5, 1.5, 1.25, 1.25, 1.5, 2.0]);
    assert_eq!(motion_loop.added_seconds(), 1.0);
}

#[test]
fn a_place_in_the_part_is_reached_once_per_pass_and_any_other_once() {
    let moments_of = |place: f32| three_passes().moments_of(place).collect::<Vec<_>>();
    assert_eq!(moments_of(0.5), [0.5]);
    assert_eq!(moments_of(1.25), [1.25, 1.75, 2.25]);
    // What lies behind the part waits for the last pass.
    assert_eq!(moments_of(1.75), [2.75]);
}

#[test]
fn the_two_clocks_agree() {
    let motion_loop = three_passes();
    for place in [0.25, 1.25, 1.75] {
        assert!(motion_loop.moments_of(place).all(|moment| (motion_loop.clip_seconds(moment) - place).abs() < 1e-5), "{place}");
    }
}

#[test]
fn a_motion_without_a_usable_part_plays_as_it_is() {
    for motion_loop in [MotionLoop::NONE, MotionLoop::NONE.with_pass_count(7), MotionLoop::new(1.5, 1.0, 7), MotionLoop::new(1.0, f32::NAN, 7), three_passes().with_pass_count(0), three_passes().with_pass_count(1)] {
        assert_eq!((motion_loop.added_seconds(), motion_loop.clip_seconds(1.9)), (0.0, 1.9), "{motion_loop:?}");
        assert_eq!(motion_loop.moments_of(1.25).collect::<Vec<_>>(), [1.25], "{motion_loop:?}");
    }
}
