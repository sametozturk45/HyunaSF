//! Unit tests of `src/db/src/create_throttle.rs`; compiled into that module as its `tests` child.

use super::*;

#[tokio::test(start_paused = true)]
async fn cooldown_expires_after_thirty_seconds() {
    let throttle = CreateThrottle::default();
    assert!(!throttle.is_cooling_down(1));
    throttle.record(1);
    assert!(throttle.is_cooling_down(1));
    assert!(!throttle.is_cooling_down(2));
    tokio::time::advance(Duration::from_secs(29)).await;
    assert!(throttle.is_cooling_down(1));
    tokio::time::advance(Duration::from_secs(1)).await;
    assert!(!throttle.is_cooling_down(1));
}
