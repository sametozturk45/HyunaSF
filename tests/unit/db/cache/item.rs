//! Unit tests of `src/db/src/cache/item.rs`; compiled into that module as its `tests` child.

use std::time::Duration;

use super::*;

fn item(id: u32, owner: u32, vnum: u32) -> PlayerItem {
    PlayerItem { id, owner, vnum, ..PlayerItem::default() }
}

#[tokio::test(start_paused = true)]
async fn item_without_owner_set_is_written_immediately_and_not_kept() {
    let now = Instant::now();
    let mut cache = ItemCache::new(300);
    let write = cache.put(item(1, 7, 100), now);
    assert_eq!(write, Some(ItemWrite::Save(item(1, 7, 100))));
    assert!(cache.is_empty());
}

#[tokio::test(start_paused = true)]
async fn item_with_owner_set_is_held_until_flush_timeout() {
    let start = Instant::now();
    let mut cache = ItemCache::new(300);
    cache.open_owner_set(7);
    assert_eq!(cache.put(item(1, 7, 100), start), None);
    assert!(cache.collect_due_writes(start + Duration::from_secs(300), 200).is_empty());
    let writes = cache.collect_due_writes(start + Duration::from_secs(301), 200);
    assert_eq!(writes, vec![ItemWrite::Save(item(1, 7, 100))]);
    assert!(cache.collect_due_writes(start + Duration::from_secs(900), 200).is_empty(), "clean after flush");
    assert_eq!(cache.len(), 1, "flush does not evict");
}

#[tokio::test(start_paused = true)]
async fn per_tick_limit_caps_flushes() {
    let start = Instant::now();
    let mut cache = ItemCache::new(1);
    cache.open_owner_set(7);
    for id in 1..=5 {
        cache.put(item(id, 7, 100), start);
    }
    let later = start + Duration::from_secs(10);
    assert_eq!(cache.collect_due_writes(later, 2).len(), 2);
    assert_eq!(cache.collect_due_writes(later, 2).len(), 2);
    assert_eq!(cache.collect_due_writes(later, 2).len(), 1);
}

#[tokio::test(start_paused = true)]
async fn owner_change_moves_item_between_sets() {
    let now = Instant::now();
    let mut cache = ItemCache::new(300);
    cache.open_owner_set(7);
    cache.open_owner_set(8);
    cache.put(item(1, 7, 100), now);
    cache.put(item(1, 8, 100), now);
    assert!(cache.items_of_owner(7, now).is_empty());
    assert_eq!(cache.items_of_owner(8, now).len(), 1);
}

#[tokio::test(start_paused = true)]
async fn vnum_zero_flushes_as_delete_and_destroy_is_immediate() {
    let start = Instant::now();
    let mut cache = ItemCache::new(1);
    cache.open_owner_set(7);
    cache.put(item(1, 7, 0), start);
    assert_eq!(cache.collect_due_writes(start + Duration::from_secs(5), 10), vec![ItemWrite::Delete(1)]);
    cache.put(item(2, 7, 100), start);
    assert_eq!(cache.destroy(2), ItemWrite::Delete(2));
    assert!(cache.get(2, start).is_none());
}

#[tokio::test(start_paused = true)]
async fn closing_an_owner_set_flushes_and_evicts_everything() {
    let now = Instant::now();
    let mut cache = ItemCache::new(300);
    cache.open_owner_set(7);
    cache.put(item(1, 7, 100), now);
    cache.insert_loaded(item(2, 7, 200), now); // clean: no write
    let writes = cache.close_owner_set(7, now);
    assert_eq!(writes, vec![ItemWrite::Save(item(1, 7, 100))]);
    assert!(cache.is_empty());
    assert!(!cache.has_owner_set(7));
}

#[tokio::test(start_paused = true)]
async fn single_item_flush_writes_once_and_keeps_the_item() {
    let now = Instant::now();
    let mut cache = ItemCache::new(300);
    cache.open_owner_set(7);
    cache.put(item(1, 7, 100), now);
    assert_eq!(cache.flush_item(1, now), Some(ItemWrite::Save(item(1, 7, 100))));
    assert_eq!(cache.flush_item(1, now), None);
    assert_eq!(cache.flush_item(99, now), None);
    assert_eq!(cache.len(), 1);
}

#[tokio::test(start_paused = true)]
async fn discarding_an_owner_set_deletes_instead_of_saving() {
    let now = Instant::now();
    let mut cache = ItemCache::new(300);
    cache.open_owner_set(7);
    cache.put(item(1, 7, 100), now);
    cache.insert_loaded(item(2, 7, 200), now);
    assert_eq!(cache.discard_owner_set(7), vec![ItemWrite::Delete(1), ItemWrite::Delete(2)]);
    assert!(cache.is_empty());
    assert!(cache.discard_owner_set(7).is_empty());
}

#[tokio::test(start_paused = true)]
async fn owner_flush_keeps_items_cached() {
    let now = Instant::now();
    let mut cache = ItemCache::new(300);
    cache.open_owner_set(7);
    cache.put(item(1, 7, 100), now);
    assert_eq!(cache.collect_owner_writes(7, now).len(), 1);
    assert!(cache.collect_owner_writes(7, now).is_empty());
    assert_eq!(cache.len(), 1);
}
