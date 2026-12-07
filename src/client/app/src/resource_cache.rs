//! A cache of loaded resources by name, shared through `Arc`. Pure: it knows nothing about the GPU or the packs;
//! the caller supplies the loader and says how many bytes the result occupies.
//!
//! Guarantees:
//!
//! * A name is loaded once. Asking again returns the same `Arc`; threads asking for a name that is being loaded
//!   wait for that one load instead of starting another. Different names load concurrently.
//! * A failed load is remembered too (a missing file stays missing), until [`ResourceCache::forget`] or
//!   [`ResourceCache::clear`].
//! * When the resident resources exceed the byte budget, the least recently used ones that nobody else holds are
//!   dropped. Resources in use are never dropped, so the budget is a target, not a hard limit.
//!
//! The eviction rule is one pure function, [`least_recently_used_victims`]; a different policy (per-kind budgets,
//! distance based priorities for streaming maps) replaces that function without touching the bookkeeping.

use std::collections::HashMap;
use std::sync::{Arc, Mutex, MutexGuard, OnceLock};

use anyhow::{Result, anyhow};

/// Counters for diagnostics and tests.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct CacheStatistics {
    /// Requests answered from the cache (including remembered failures).
    pub hits: u64,
    /// Loads that succeeded.
    pub loads: u64,
    /// Loads that failed.
    pub failures: u64,
    /// Resources dropped to get back under the budget.
    pub evictions: u64,
    /// Resources currently held.
    pub resident_count: usize,
    /// Their total size.
    pub resident_bytes: u64,
}

/// A resource the eviction rule may drop.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EvictionCandidate {
    pub name: String,
    pub size_bytes: u64,
    /// Larger is more recent.
    pub last_used: u64,
}

/// The names to drop so that `resident_bytes` falls to `maximum_bytes` or as close to it as the candidates allow:
/// oldest use first.
pub fn least_recently_used_victims(mut candidates: Vec<EvictionCandidate>, resident_bytes: u64, maximum_bytes: u64) -> Vec<String> {
    candidates.sort_by_key(|candidate| candidate.last_used);
    let mut remaining_bytes = resident_bytes;
    let mut victims = Vec::new();
    for candidate in candidates {
        if remaining_bytes <= maximum_bytes {
            break;
        }
        remaining_bytes = remaining_bytes.saturating_sub(candidate.size_bytes);
        victims.push(candidate.name);
    }
    victims
}

struct LoadedResource<Resource> {
    resource: Arc<Resource>,
    size_bytes: u64,
}

/// Filled exactly once, by the first request for the name; later requests wait on it.
type ResourceSlot<Resource> = Arc<OnceLock<Result<LoadedResource<Resource>, String>>>;

struct CacheEntry<Resource> {
    slot: ResourceSlot<Resource>,
    last_used: u64,
}

struct CacheState<Resource> {
    entries: HashMap<String, CacheEntry<Resource>>,
    /// Counts requests; orders entries by recency.
    clock: u64,
    statistics: CacheStatistics,
}

pub struct ResourceCache<Resource> {
    state: Mutex<CacheState<Resource>>,
    maximum_bytes: u64,
}

impl<Resource> ResourceCache<Resource> {
    /// A cache that starts dropping unused resources once they total more than `maximum_bytes`.
    pub fn new(maximum_bytes: u64) -> Self {
        Self { state: Mutex::new(CacheState { entries: HashMap::new(), clock: 0, statistics: CacheStatistics::default() }), maximum_bytes }
    }

    fn state(&self) -> MutexGuard<'_, CacheState<Resource>> {
        // A loader that panicked never held this lock, so the state behind a poisoned lock is still consistent.
        self.state.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
    }

    /// The resource called `name`. On first use `load` produces it together with its size in bytes; afterwards the
    /// cached one is returned and `load` is not called.
    pub fn get_or_load(&self, name: &str, load: impl FnOnce() -> Result<(Resource, u64)>) -> Result<Arc<Resource>> {
        let slot = {
            let mut state = self.state();
            state.clock += 1;
            let clock = state.clock;
            let entry = state.entries.entry(name.to_string()).or_insert_with(|| CacheEntry { slot: Arc::new(OnceLock::new()), last_used: clock });
            entry.last_used = clock;
            entry.slot.clone()
        };
        // The lock is not held while loading: other names stay available, and the slot makes this name wait.
        let mut loaded_by_this_call = false;
        let outcome = slot.get_or_init(|| {
            loaded_by_this_call = true;
            load().map(|(resource, size_bytes)| LoadedResource { resource: Arc::new(resource), size_bytes }).map_err(|error| format!("{error:#}"))
        });
        let result = match outcome {
            Ok(loaded) => Ok(loaded.resource.clone()),
            Err(message) => Err(anyhow!("{message}")),
        };

        let mut state = self.state();
        match (loaded_by_this_call, result.is_ok()) {
            (false, _) => state.statistics.hits += 1,
            (true, true) => state.statistics.loads += 1,
            (true, false) => state.statistics.failures += 1,
        }
        if loaded_by_this_call && result.is_ok() {
            self.evict_over_budget(&mut state);
        }
        result
    }

    /// Drops unused resources, least recently used first, while the budget is exceeded. `result` clones held by
    /// callers (including the one that triggered this) keep their resources out of the candidates.
    fn evict_over_budget(&self, state: &mut CacheState<Resource>) {
        let resident_bytes = Self::resident(state).1;
        if resident_bytes <= self.maximum_bytes {
            return;
        }
        let candidates = state
            .entries
            .iter()
            .filter_map(|(name, entry)| match entry.slot.get() {
                Some(Ok(loaded)) if Arc::strong_count(&loaded.resource) == 1 => Some(EvictionCandidate { name: name.clone(), size_bytes: loaded.size_bytes, last_used: entry.last_used }),
                _ => None,
            })
            .collect();
        for victim in least_recently_used_victims(candidates, resident_bytes, self.maximum_bytes) {
            state.entries.remove(&victim);
            state.statistics.evictions += 1;
        }
    }

    /// (count, bytes) of the successfully loaded resources.
    fn resident(state: &CacheState<Resource>) -> (usize, u64) {
        state.entries.values().filter_map(|entry| entry.slot.get()?.as_ref().ok()).fold((0, 0), |(count, bytes), loaded| (count + 1, bytes + loaded.size_bytes))
    }

    /// Whether `name` is loaded right now.
    pub fn contains(&self, name: &str) -> bool {
        self.state().entries.get(name).is_some_and(|entry| matches!(entry.slot.get(), Some(Ok(_))))
    }

    /// Makes the next request for `name` load it again (after the file changed, or to retry a failure). Holders of
    /// the old `Arc` keep it.
    pub fn forget(&self, name: &str) {
        self.state().entries.remove(name);
    }

    /// Forgets everything.
    pub fn clear(&self) {
        self.state().entries.clear();
    }

    pub fn statistics(&self) -> CacheStatistics {
        let state = self.state();
        let (resident_count, resident_bytes) = Self::resident(&state);
        CacheStatistics { resident_count, resident_bytes, ..state.statistics }
    }
}

#[cfg(test)]
#[path = "../../../../tests/unit/client/app/resource_cache.rs"]
mod tests;
