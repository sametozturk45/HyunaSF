//! Unit tests of `src/client/app/src/frame_pacer.rs`; compiled into that module as its `tests` child.

use super::*;

/// How many frames begin within `duration` when each begins `lateness` after it was due.
fn frames_within(duration: Duration, lateness: Duration, limit: Option<NonZeroU32>) -> u32 {
    let started = Instant::now();
    let (mut pacer, mut now, mut frames) = (FramePacer::default(), started, 0);
    while now < started + duration {
        pacer.frame_began(now, limit);
        frames += 1;
        now = pacer.wait_until(now).unwrap_or(now) + lateness;
    }
    frames
}

#[test]
fn frames_that_begin_a_little_late_still_reach_the_limit() {
    let frames = frames_within(Duration::from_secs(1), Duration::from_micros(300), NonZeroU32::new(240));
    assert!((239..=241).contains(&frames), "{frames} frames in a second");
}

#[test]
fn without_a_limit_no_frame_waits() {
    let now = Instant::now();
    let mut pacer = FramePacer::default();
    assert_eq!(pacer.wait_until(now), None);
    pacer.frame_began(now, NonZeroU32::new(10));
    assert!(pacer.wait_until(now).is_some());
    pacer.frame_began(now, None);
    assert_eq!(pacer.wait_until(now), None, "the limit was taken away");
}

#[test]
fn a_long_frame_is_not_made_up_for_by_a_burst() {
    let (started, limit, interval) = (Instant::now(), NonZeroU32::new(100), Duration::from_millis(10));
    let mut pacer = FramePacer::default();
    pacer.frame_began(started, limit);
    let after_the_stall = started + Duration::from_secs(3);
    pacer.frame_began(after_the_stall, limit);
    assert_eq!(pacer.wait_until(after_the_stall), None);
    pacer.frame_began(after_the_stall, limit);
    assert_eq!(pacer.wait_until(after_the_stall), Some(after_the_stall + interval));
}
