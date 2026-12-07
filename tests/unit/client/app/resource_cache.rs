//! Unit tests of `src/client/app/src/resource_cache.rs`; compiled into that module as its `tests` child.

use std::sync::Barrier;
use std::sync::atomic::{AtomicUsize, Ordering};

use anyhow::bail;

use super::*;

fn candidate(name: &str, size_bytes: u64, last_used: u64) -> EvictionCandidate {
    EvictionCandidate { name: name.to_string(), size_bytes, last_used }
}

#[test]
fn a_name_is_loaded_once_and_shared() {
    let cache = ResourceCache::new(1000);
    let first = cache.get_or_load("a", || Ok((String::from("value"), 10))).unwrap();
    let second = cache.get_or_load("a", || panic!("must not load again")).unwrap();
    assert!(Arc::ptr_eq(&first, &second));
    assert!(cache.contains("a") && !cache.contains("b"));
    assert_eq!(cache.statistics(), CacheStatistics { hits: 1, loads: 1, failures: 0, evictions: 0, resident_count: 1, resident_bytes: 10 });
}

#[test]
fn failures_are_remembered_until_forgotten() {
    let cache: ResourceCache<u32> = ResourceCache::new(1000);
    let error = cache.get_or_load("missing", || bail!("dosya yok")).unwrap_err();
    assert_eq!(error.to_string(), "dosya yok");
    assert_eq!(cache.get_or_load("missing", || panic!("must not retry")).unwrap_err().to_string(), "dosya yok");
    assert_eq!(cache.statistics(), CacheStatistics { hits: 1, failures: 1, ..CacheStatistics::default() });
    cache.forget("missing");
    assert_eq!(*cache.get_or_load("missing", || Ok((7, 1))).unwrap(), 7);
}

#[test]
fn concurrent_requests_share_one_load() {
    const THREAD_COUNT: usize = 8;
    let cache = ResourceCache::new(1000);
    let load_count = AtomicUsize::new(0);
    let barrier = Barrier::new(THREAD_COUNT);
    let resources: Vec<Arc<usize>> = std::thread::scope(|scope| {
        let handles: Vec<_> = (0..THREAD_COUNT)
            .map(|_| {
                scope.spawn(|| {
                    barrier.wait();
                    cache
                        .get_or_load("shared", || {
                            // Long enough for every other thread to arrive while this load is running.
                            std::thread::sleep(std::time::Duration::from_millis(50));
                            Ok((load_count.fetch_add(1, Ordering::SeqCst), 1))
                        })
                        .unwrap()
                })
            })
            .collect();
        handles.into_iter().map(|handle| handle.join().unwrap()).collect()
    });
    assert_eq!(load_count.load(Ordering::SeqCst), 1);
    assert!(resources.iter().all(|resource| Arc::ptr_eq(resource, &resources[0])));
    let statistics = cache.statistics();
    assert_eq!((statistics.loads, statistics.hits), (1, THREAD_COUNT as u64 - 1));
}

#[test]
fn the_oldest_unused_resources_are_evicted_over_budget() {
    let cache = ResourceCache::new(25);
    drop(cache.get_or_load("a", || Ok(('a', 10))).unwrap());
    drop(cache.get_or_load("b", || Ok(('b', 10))).unwrap());
    // Using "a" again makes "b" the oldest.
    drop(cache.get_or_load("a", || panic!("cached")).unwrap());
    drop(cache.get_or_load("c", || Ok(('c', 10))).unwrap());
    assert!(cache.contains("a") && !cache.contains("b") && cache.contains("c"));
    let statistics = cache.statistics();
    assert_eq!((statistics.evictions, statistics.resident_count, statistics.resident_bytes), (1, 2, 20));
    // An evicted name is simply loaded again.
    assert_eq!(*cache.get_or_load("b", || Ok(('B', 10))).unwrap(), 'B');
}

#[test]
fn resources_in_use_are_never_evicted() {
    let cache = ResourceCache::new(15);
    let held = cache.get_or_load("held", || Ok((1, 10))).unwrap();
    let also_held = cache.get_or_load("also held", || Ok((2, 10))).unwrap();
    assert!(cache.contains("held") && cache.contains("also held"));
    assert_eq!(cache.statistics().resident_bytes, 20);
    drop(held);
    drop(cache.get_or_load("new", || Ok((3, 10))).unwrap());
    // "held" was released and is the oldest; "new" itself is the next oldest unused one.
    assert!(!cache.contains("held") && cache.contains("also held"));
    assert_eq!(*also_held, 2);
    cache.clear();
    assert_eq!(cache.statistics().resident_count, 0);
}

#[test]
fn victims_are_chosen_oldest_first_until_the_budget_fits() {
    let candidates = vec![candidate("new", 10, 9), candidate("old", 10, 1), candidate("middle", 10, 5)];
    assert_eq!(least_recently_used_victims(candidates.clone(), 30, 15), ["old", "middle"]);
    assert_eq!(least_recently_used_victims(candidates.clone(), 30, 30), Vec::<String>::new());
    // Not enough candidates to reach the budget: all of them go.
    assert_eq!(least_recently_used_victims(candidates, 100, 0).len(), 3);
}
