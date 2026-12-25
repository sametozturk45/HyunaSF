//! One cached record with the original `cache<T>` bookkeeping (see `legacy .../common/cache.h`).

use std::time::Duration;
use tokio::time::Instant;

/// Upper bound the original applies to configured expiry times (`MIN(1800, seconds)`).
pub const MAXIMUM_EXPIRE_SECONDS: u64 = 1800;

/// A cached value plus the timestamps that drive write-behind flushing.
///
/// Uses [`tokio::time::Instant`] so tests can control the clock with `tokio::time::pause()`.
#[derive(Debug, Clone)]
pub struct CacheEntry<V> {
    value: V,
    /// True when the value changed since the last flush (original `m_bNeedQuery`).
    dirty: bool,
    last_access: Instant,
    last_flush: Instant,
    expire: Duration,
}

impl<V> CacheEntry<V> {
    /// Creates an entry. `dirty == false` is used for values freshly read from SQL (original `bSkipQuery`).
    pub fn new(value: V, dirty: bool, expire_seconds: u64, now: Instant) -> Self {
        Self {
            value,
            dirty,
            last_access: now,
            // The original initialises the flush clock at construction time.
            last_flush: now,
            expire: Duration::from_secs(expire_seconds.min(MAXIMUM_EXPIRE_SECONDS)),
        }
    }

    pub fn value(&self) -> &V {
        &self.value
    }

    pub fn is_dirty(&self) -> bool {
        self.dirty
    }

    /// Replaces the value and marks it dirty (original `Put`).
    pub fn replace(&mut self, value: V, dirty: bool, now: Instant) {
        self.value = value;
        self.last_access = now;
        if dirty {
            self.dirty = true;
        }
    }

    /// Reads the value without refreshing the access time (original `Get(false)`).
    pub fn peek(&self) -> &V {
        &self.value
    }

    /// Time since the last access (the original `logoff_interval` of a cached player).
    pub fn idle_for(&self, now: Instant) -> Duration {
        now.saturating_duration_since(self.last_access)
    }

    /// Mutates the value in place and marks it dirty.
    pub fn modify(&mut self, now: Instant, change: impl FnOnce(&mut V)) {
        change(&mut self.value);
        self.last_access = now;
        self.dirty = true;
    }

    /// The value handed out by [`Self::take_for_flush`] did not reach the database: the next flush tries again.
    pub fn mark_unsaved(&mut self) {
        self.dirty = true;
    }

    /// Reads the value and refreshes the access time (original `Get(true)`).
    pub fn touch(&mut self, now: Instant) -> &V {
        self.last_access = now;
        &self.value
    }

    /// Original `CheckFlushTimeout`: dirty and not flushed for longer than the expiry.
    pub fn is_flush_due(&self, now: Instant) -> bool {
        self.dirty && now.saturating_duration_since(self.last_flush) > self.expire
    }

    /// Original `CheckTimeout`: not accessed for longer than the expiry.
    pub fn is_expired(&self, now: Instant) -> bool {
        now.saturating_duration_since(self.last_access) > self.expire
    }

    /// Original `Flush`: when dirty, hands out the value to persist and marks the entry clean.
    ///
    /// The dirty flag is cleared *before* the SQL result is known, exactly like the original
    /// (a failed query is logged and dropped, never retried).
    pub fn take_for_flush(&mut self, now: Instant) -> Option<&V> {
        if !self.dirty {
            return None;
        }
        self.dirty = false;
        self.last_flush = now;
        Some(&self.value)
    }
}

#[cfg(test)]
#[path = "../../../../tests/unit/db/cache/entry.rs"]
mod tests;
