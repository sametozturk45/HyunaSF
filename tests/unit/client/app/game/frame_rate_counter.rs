//! Unit tests of `src/client/app/src/game/frame_rate_counter.rs`; compiled into that module as its `tests` child.

use super::*;

#[test]
fn nothing_is_known_before_the_second_frame() {
    let mut counter = FrameRateCounter::default();
    assert_eq!(counter.frames_per_second(), None);
    counter.record_frame(1.0);
    assert_eq!((counter.frames_per_second(), counter.frame_milliseconds()), (None, None));
}

#[test]
fn a_steady_pace_is_reported_as_it_is() {
    let mut counter = FrameRateCounter::default();
    for frame in 0..600 {
        counter.record_frame(f64::from(frame) / 240.0);
    }
    assert!((counter.frames_per_second().unwrap() - 240.0).abs() < 1e-6);
    assert!((counter.frame_milliseconds().unwrap() - 1000.0 / 240.0).abs() < 1e-6);
}

#[test]
fn the_rate_follows_a_change_within_the_averaging_window() {
    let mut counter = FrameRateCounter::default();
    let mut now = 0.0;
    for _ in 0..240 {
        now += 1.0 / 240.0;
        counter.record_frame(now);
    }
    // The pace drops to 30 frames per second; one window later nothing of the fast frames is left.
    for _ in 0..30 {
        now += 1.0 / 30.0;
        counter.record_frame(now);
    }
    assert!((counter.frames_per_second().unwrap() - 30.0).abs() < 1e-6);
    // A long pause (a loading hitch) is one slow frame, not a division by zero.
    counter.record_frame(now + 5.0);
    assert!((counter.frames_per_second().unwrap() - 0.2).abs() < 1e-6);
}
