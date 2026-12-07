//! Unit tests of `src/db/src/cache/price_list.rs`; compiled into that module as its `tests` child.

use std::time::Duration;

use super::*;

fn price(vnum: u32, price: u32) -> ItemPriceInfo {
    ItemPriceInfo { vnum, price }
}

#[test]
fn merge_puts_the_update_first_and_keeps_untouched_old_entries() {
    let merged = merge_price_lists(&[price(1, 10), price(2, 20), price(3, 30)], &[price(2, 99), price(4, 40)]);
    assert_eq!(merged, vec![price(2, 99), price(4, 40), price(1, 10), price(3, 30)]);
}

#[test]
fn merge_never_exceeds_the_capacity() {
    let old: Vec<_> = (1..=40).map(|vnum| price(vnum, 1)).collect();
    let update: Vec<_> = (100..130).map(|vnum| price(vnum, 2)).collect();
    let merged = merge_price_lists(&old, &update);
    assert_eq!(merged.len(), 40);
    assert_eq!(merged[29], price(129, 2));
    assert_eq!(merged[30], price(1, 1), "the oldest entries fill what is left");
}

#[tokio::test(start_paused = true)]
async fn only_dirty_lists_are_flushed_and_dropped() {
    let start = Instant::now();
    let mut cache = PriceListCache::new(540);
    cache.insert_loaded(1, &[price(1, 10)], start);
    cache.insert_loaded(2, &[price(2, 20)], start);
    assert!(cache.update(2, &[price(3, 30)], start));
    assert!(!cache.update(9, &[], start));

    assert!(cache.collect_due(start + Duration::from_secs(540)).is_empty());
    let writes = cache.collect_due(start + Duration::from_secs(541));
    assert_eq!(writes.len(), 1);
    assert_eq!((writes[0].owner_id, writes[0].count), (2, 2));
    assert!(!cache.contains(2), "a flushed list leaves the cache");
    assert!(cache.contains(1), "clean lists stay (original behaviour)");
}

#[tokio::test(start_paused = true)]
async fn collect_all_keeps_entries_and_writes_each_dirty_list_once() {
    let start = Instant::now();
    let mut cache = PriceListCache::new(540);
    cache.insert_loaded(1, &[], start);
    cache.update(1, &[price(5, 50)], start);
    assert_eq!(cache.collect_all(start).len(), 1);
    assert!(cache.collect_all(start).is_empty());
    assert_eq!(entries_of(&cache.peek(1).unwrap()), &[price(5, 50)]);
}
