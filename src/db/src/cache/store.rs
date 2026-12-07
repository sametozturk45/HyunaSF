//! Storage backend abstraction for cache entries (Strategy pattern).
//!
//! Only the in-RAM backend exists, mirroring the original server. A different backend
//! (for example Redis) could be added later without touching the cache logic.

use std::collections::BTreeMap;

use super::entry::CacheEntry;

/// Key/value storage for [`CacheEntry`] records. Iteration order must be deterministic (ascending key),
/// matching the original `std::map`.
pub trait EntryStore<V>: Send {
    fn get_mut(&mut self, key: u32) -> Option<&mut CacheEntry<V>>;
    fn insert(&mut self, key: u32, entry: CacheEntry<V>);
    fn remove(&mut self, key: u32) -> Option<CacheEntry<V>>;
    /// Snapshot of all keys in ascending order, so callers can mutate while iterating.
    fn keys(&self) -> Vec<u32>;
    fn len(&self) -> usize;

    fn is_empty(&self) -> bool {
        self.len() == 0
    }
}

/// In-memory backend.
#[derive(Debug)]
pub struct MemoryEntryStore<V> {
    entries: BTreeMap<u32, CacheEntry<V>>,
}

impl<V> Default for MemoryEntryStore<V> {
    fn default() -> Self {
        Self { entries: BTreeMap::new() }
    }
}

impl<V: Send> EntryStore<V> for MemoryEntryStore<V> {
    fn get_mut(&mut self, key: u32) -> Option<&mut CacheEntry<V>> {
        self.entries.get_mut(&key)
    }

    fn insert(&mut self, key: u32, entry: CacheEntry<V>) {
        self.entries.insert(key, entry);
    }

    fn remove(&mut self, key: u32) -> Option<CacheEntry<V>> {
        self.entries.remove(&key)
    }

    fn keys(&self) -> Vec<u32> {
        self.entries.keys().copied().collect()
    }

    fn len(&self) -> usize {
        self.entries.len()
    }
}
