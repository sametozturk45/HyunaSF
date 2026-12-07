//! Unit tests of `src/db/src/cache/entry.rs`; compiled into that module as its `tests` child.

use super::*;

#[tokio::test(start_paused = true)]
async fn flush_is_due_only_when_dirty_and_older_than_expire() {
    let start = Instant::now();
    let mut entry = CacheEntry::new(1u32, true, 10, start);
    assert!(!entry.is_flush_due(start + Duration::from_secs(10)), "strictly greater than expire");
    assert!(entry.is_flush_due(start + Duration::from_secs(11)));
    assert!(entry.take_for_flush(start).is_some());
    assert!(!entry.is_flush_due(start + Duration::from_secs(100)), "clean entries never flush");
    assert!(entry.take_for_flush(start).is_none());
}

#[tokio::test(start_paused = true)]
async fn touch_postpones_expiry_but_not_flush() {
    let start = Instant::now();
    let mut entry = CacheEntry::new(1u32, true, 10, start);
    entry.touch(start + Duration::from_secs(8));
    assert!(!entry.is_expired(start + Duration::from_secs(15)));
    assert!(entry.is_flush_due(start + Duration::from_secs(15)));
}

#[tokio::test(start_paused = true)]
async fn expire_is_capped_like_the_original() {
    let start = Instant::now();
    let entry = CacheEntry::new(1u32, false, 99_999, start);
    assert!(entry.is_expired(start + Duration::from_secs(1801)));
    assert!(!entry.is_expired(start + Duration::from_secs(1800)));
}
