//! Player-row write-behind cache (original `CPlayerTableCache`) and the logout tracker.

use std::collections::BTreeMap;
use std::time::Duration;

use hyunasf_protocol::generated::tables::PlayerTable;
use tokio::time::Instant;

use super::entry::CacheEntry;
use super::store::{EntryStore, MemoryEntryStore};

/// What [`PlayerCache::collect_due`] found for one player on a timer tick.
#[derive(Debug, Clone, PartialEq)]
pub struct PlayerTickAction {
    pub player_id: u32,
    /// Value to write now (None when the entry was not dirty).
    pub write: Option<PlayerTable>,
    /// True when the entry timed out: the owner's items must be flushed too (original `UpdateItemCacheSet`).
    pub flush_owner_items: bool,
}

pub struct PlayerCache {
    store: Box<dyn EntryStore<PlayerTable>>,
    expire_seconds: u64,
}

impl PlayerCache {
    pub fn new(expire_seconds: u64) -> Self {
        Self::with_store(Box::<MemoryEntryStore<PlayerTable>>::default(), expire_seconds)
    }

    pub fn with_store(store: Box<dyn EntryStore<PlayerTable>>, expire_seconds: u64) -> Self {
        Self { store, expire_seconds }
    }

    /// Stores a changed player row (original `PutPlayerCache`): dirty until flushed.
    pub fn put(&mut self, player: PlayerTable, now: Instant) {
        match self.store.get_mut(player.id) {
            Some(entry) => entry.replace(player, true, now),
            None => self.store.insert(player.id, CacheEntry::new(player.clone(), true, self.expire_seconds, now)),
        }
    }

    /// Stores a row freshly read from SQL: clean, nothing to write.
    pub fn insert_loaded(&mut self, player: PlayerTable, now: Instant) {
        self.store.insert(player.id, CacheEntry::new(player, false, self.expire_seconds, now));
    }

    pub fn get(&mut self, player_id: u32, now: Instant) -> Option<PlayerTable> {
        self.store.get_mut(player_id).map(|entry| entry.touch(now).clone())
    }

    /// Reads a player without refreshing its access time (original `Get(false)`).
    pub fn peek(&mut self, player_id: u32) -> Option<PlayerTable> {
        self.store.get_mut(player_id).map(|entry| entry.peek().clone())
    }

    /// Original `GetPlayerCache` + `Get()`: the row with `logoff_interval` set to the seconds since its
    /// last access; the access time is refreshed afterwards.
    pub fn get_for_load(&mut self, player_id: u32, now: Instant) -> Option<PlayerTable> {
        let entry = self.store.get_mut(player_id)?;
        let mut player = entry.peek().clone();
        player.logoff_interval = u32::try_from(entry.idle_for(now).as_secs()).unwrap_or(u32::MAX);
        entry.touch(now);
        Some(player)
    }

    pub fn contains(&mut self, player_id: u32) -> bool {
        self.store.get_mut(player_id).is_some()
    }

    pub fn len(&self) -> usize {
        self.store.len()
    }

    pub fn is_empty(&self) -> bool {
        self.store.is_empty()
    }

    /// Original `QUERY_FLUSH_CACHE`/`FlushPlayerCacheSet`: the value to write now, if dirty.
    pub fn flush(&mut self, player_id: u32, now: Instant) -> Option<PlayerTable> {
        self.store.get_mut(player_id)?.take_for_flush(now).cloned()
    }

    /// A flushed row could not be written: it is written with the next flush.
    pub fn mark_unsaved(&mut self, player_id: u32) {
        if let Some(entry) = self.store.get_mut(player_id) {
            entry.mark_unsaved();
        }
    }

    /// True when the row holds a change that was not handed out for writing yet.
    pub fn has_unsaved(&mut self, player_id: u32) -> bool {
        self.store.get_mut(player_id).is_some_and(|entry| entry.is_dirty())
    }

    /// Drops a player without writing it (the character was deleted).
    pub fn discard(&mut self, player_id: u32) {
        self.store.remove(player_id);
    }

    /// Flushes and removes a player (original `FlushPlayerCacheSet`).
    pub fn evict(&mut self, player_id: u32, now: Instant) -> Option<PlayerTable> {
        let mut entry = self.store.remove(player_id)?;
        entry.take_for_flush(now).cloned()
    }

    /// Original `UpdatePlayerCache`: timed-out entries flush (and request an item flush), otherwise
    /// dirty entries past their flush timeout flush.
    pub fn collect_due(&mut self, now: Instant) -> Vec<PlayerTickAction> {
        let mut actions = Vec::new();
        for player_id in self.store.keys() {
            let Some(entry) = self.store.get_mut(player_id) else { continue };
            if entry.is_expired(now) {
                let write = entry.take_for_flush(now).cloned();
                actions.push(PlayerTickAction { player_id, write, flush_owner_items: true });
            } else if entry.is_flush_due(now) {
                let write = entry.take_for_flush(now).cloned();
                actions.push(PlayerTickAction { player_id, write, flush_owner_items: false });
            }
        }
        actions
    }

    /// Flushes every dirty player (clean shutdown).
    pub fn collect_all(&mut self, now: Instant) -> Vec<PlayerTable> {
        self.store.keys().into_iter().filter_map(|id| self.flush(id, now)).collect()
    }
}

/// Players that logged out and wait for their cache to be written and dropped
/// (original `m_map_logout`, `g_iLogoutSeconds`).
#[derive(Debug)]
pub struct LogoutTracker {
    logged_out_at: BTreeMap<u32, Instant>,
    linger: Duration,
}

impl LogoutTracker {
    pub fn new(linger_seconds: u64) -> Self {
        Self { logged_out_at: BTreeMap::new(), linger: Duration::from_secs(linger_seconds) }
    }

    /// Original `InsertLogoutPlayer`: refreshes the time when already present.
    pub fn record(&mut self, player_id: u32, now: Instant) {
        self.logged_out_at.insert(player_id, now);
    }

    /// Original `PLAYER_LOAD` behaviour: a returning player is no longer logged out.
    pub fn forget(&mut self, player_id: u32) {
        self.logged_out_at.remove(&player_id);
    }

    pub fn contains(&self, player_id: u32) -> bool {
        self.logged_out_at.contains_key(&player_id)
    }

    /// True when the player logged out longer ago than the linger time and did not come back.
    pub fn is_expired(&self, player_id: u32, now: Instant) -> bool {
        self.logged_out_at.get(&player_id).is_some_and(|at| now.saturating_duration_since(*at) > self.linger)
    }

    /// Players whose logout is older than the linger time. They stay recorded until [`Self::forget`]: writing their
    /// rows takes a while, and one that comes back meanwhile must be noticed.
    pub fn expired(&self, now: Instant) -> Vec<u32> {
        self.logged_out_at.keys().copied().filter(|player_id| self.is_expired(*player_id, now)).collect()
    }
}

#[cfg(test)]
#[path = "../../../../tests/unit/db/cache/player.rs"]
mod tests;
