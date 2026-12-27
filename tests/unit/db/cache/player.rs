//! Unit tests of `src/db/src/cache/player.rs`; compiled into that module as its `tests` child.

use super::*;

fn player(id: u32) -> PlayerTable {
    PlayerTable { id, ..PlayerTable::default() }
}

#[tokio::test(start_paused = true)]
async fn dirty_player_flushes_after_timeout_but_stays_cached() {
    let start = Instant::now();
    let mut cache = PlayerCache::new(420);
    cache.put(player(1), start);
    // Accessed recently, so only the flush timeout applies.
    cache.get(1, start + Duration::from_secs(400));
    let actions = cache.collect_due(start + Duration::from_secs(421));
    assert_eq!(actions, vec![PlayerTickAction { player_id: 1, write: Some(player(1)), flush_owner_items: false }]);
    assert!(cache.contains(1));
}

#[tokio::test(start_paused = true)]
async fn idle_player_requests_item_flush_too() {
    let start = Instant::now();
    let mut cache = PlayerCache::new(420);
    cache.put(player(1), start);
    let actions = cache.collect_due(start + Duration::from_secs(421));
    assert!(actions[0].flush_owner_items);
    assert!(actions[0].write.is_some());
}

#[tokio::test(start_paused = true)]
async fn load_reports_the_idle_time_as_logoff_interval() {
    let start = Instant::now();
    let mut cache = PlayerCache::new(420);
    cache.put(player(1), start);
    let loaded = cache.get_for_load(1, start + Duration::from_secs(90)).unwrap();
    assert_eq!(loaded.logoff_interval, 90);
    // The load refreshed the access time.
    assert_eq!(cache.get_for_load(1, start + Duration::from_secs(100)).unwrap().logoff_interval, 10);
    assert!(cache.peek(2).is_none());
}

#[tokio::test(start_paused = true)]
async fn loaded_player_is_clean() {
    let start = Instant::now();
    let mut cache = PlayerCache::new(420);
    cache.insert_loaded(player(1), start);
    assert!(cache.flush(1, start).is_none());
    assert!(cache.evict(1, start).is_none());
    assert!(cache.is_empty());
}

#[tokio::test(start_paused = true)]
async fn logout_tracker_expires_and_refreshes() {
    let start = Instant::now();
    let mut tracker = LogoutTracker::new(600);
    tracker.record(1, start);
    tracker.record(2, start);
    tracker.record(1, start + Duration::from_secs(300)); // refreshed
    assert_eq!(tracker.expired(start + Duration::from_secs(601)), vec![2]);
    assert!(tracker.contains(2), "recorded until its rows are written");
    tracker.forget(2);
    assert!(tracker.contains(1));
    tracker.forget(1);
    assert!(tracker.expired(start + Duration::from_secs(5000)).is_empty());
}
