//! Item write-behind cache with per-owner sets (original `CItemCache` + `m_map_pkItemCacheSetPtr`).
//!
//! This type is a pure state machine: every mutating call returns the SQL writes that must happen
//! *now*; the caller ([`super::service::CacheService`]) executes them. That keeps the logic testable
//! without a database and guarantees no lock is held across an `await`.

use std::collections::{BTreeSet, HashMap};

use hyunasf_protocol::generated::tables::PlayerItem;
use tokio::time::Instant;

use super::entry::CacheEntry;
use super::store::{EntryStore, MemoryEntryStore};

/// A SQL write the cache asks its caller to perform.
#[derive(Debug, Clone, PartialEq)]
pub enum ItemWrite {
    /// Insert-or-update the item row.
    Save(PlayerItem),
    /// Delete the item row (original: vnum set to 0 and flushed).
    Delete(u32),
}

impl ItemWrite {
    pub fn item_id(&self) -> u32 {
        match self {
            Self::Save(item) => item.id,
            Self::Delete(item_id) => *item_id,
        }
    }

    /// Chooses the write for a flushed value: vnum 0 means "deleted" (original `CItemCache::OnFlush`).
    fn for_value(item: &PlayerItem) -> Self {
        if item.vnum == 0 { Self::Delete(item.id) } else { Self::Save(item.clone()) }
    }
}

pub struct ItemCache {
    store: Box<dyn EntryStore<PlayerItem>>,
    /// Item ids per owner. An owner has a set only while the player is loaded/cached.
    owner_sets: HashMap<u32, BTreeSet<u32>>,
    expire_seconds: u64,
}

impl ItemCache {
    pub fn new(expire_seconds: u64) -> Self {
        Self::with_store(Box::<MemoryEntryStore<PlayerItem>>::default(), expire_seconds)
    }

    pub fn with_store(store: Box<dyn EntryStore<PlayerItem>>, expire_seconds: u64) -> Self {
        Self { store, owner_sets: HashMap::new(), expire_seconds }
    }

    /// Original `CreateItemCacheSet`: items of this owner are cached from now on.
    pub fn open_owner_set(&mut self, owner: u32) {
        self.owner_sets.entry(owner).or_default();
    }

    pub fn has_owner_set(&self, owner: u32) -> bool {
        self.owner_sets.contains_key(&owner)
    }

    pub fn len(&self) -> usize {
        self.store.len()
    }

    pub fn is_empty(&self) -> bool {
        self.store.is_empty()
    }

    /// Reads an item (refreshing its access time).
    pub fn get(&mut self, item_id: u32, now: Instant) -> Option<PlayerItem> {
        self.store.get_mut(item_id).map(|entry| entry.touch(now).clone())
    }

    /// Items of an owner currently held in the cache, in ascending id order.
    pub fn items_of_owner(&mut self, owner: u32, now: Instant) -> Vec<PlayerItem> {
        let ids: Vec<u32> = self.owner_sets.get(&owner).map(|set| set.iter().copied().collect()).unwrap_or_default();
        ids.into_iter().filter_map(|id| self.get(id, now)).collect()
    }

    /// Registers an item read from SQL (original `PutItemCache(.., bSkipQuery = true)`): clean, no write.
    pub fn insert_loaded(&mut self, item: PlayerItem, now: Instant) {
        let (item_id, owner) = (item.id, item.owner);
        self.store.insert(item_id, CacheEntry::new(item, false, self.expire_seconds, now));
        if let Some(set) = self.owner_sets.get_mut(&owner) {
            set.insert(item_id);
        }
    }

    /// Original `PutItemCache(.., false)`: stores a changed item and returns a write to run immediately
    /// when the owner has no set (deviation: such an item is then *not* kept in RAM, the original leaked it).
    pub fn put(&mut self, item: PlayerItem, now: Instant) -> Option<ItemWrite> {
        let (item_id, new_owner) = (item.id, item.owner);

        // Owner change: unlink from the previous owner's set first.
        if let Some(entry) = self.store.get_mut(item_id) {
            let previous_owner = entry.value().owner;
            if previous_owner != new_owner
                && let Some(set) = self.owner_sets.get_mut(&previous_owner)
            {
                set.remove(&item_id);
            }
        }

        if !self.owner_sets.contains_key(&new_owner) {
            self.store.remove(item_id);
            return Some(ItemWrite::for_value(&item));
        }

        match self.store.get_mut(item_id) {
            Some(entry) => entry.replace(item, true, now),
            None => self.store.insert(item_id, CacheEntry::new(item, true, self.expire_seconds, now)),
        }
        self.owner_sets.entry(new_owner).or_default().insert(item_id);
        None
    }

    /// Original `QUERY_ITEM_DESTROY`: vnum becomes 0 and the row is deleted immediately.
    pub fn destroy(&mut self, item_id: u32) -> ItemWrite {
        self.evict(item_id);
        ItemWrite::Delete(item_id)
    }

    /// Drops an item from the cache without writing it (safebox/mall items are written by the caller directly).
    pub fn evict(&mut self, item_id: u32) {
        if let Some(entry) = self.store.remove(item_id)
            && let Some(set) = self.owner_sets.get_mut(&entry.value().owner)
        {
            set.remove(&item_id);
        }
    }

    /// Original `QUERY_ITEM_FLUSH`: writes one dirty item now, keeping it cached.
    pub fn flush_item(&mut self, item_id: u32, now: Instant) -> Option<ItemWrite> {
        self.store.get_mut(item_id)?.take_for_flush(now).map(ItemWrite::for_value)
    }

    /// A flushed item could not be written: it is written with the next flush.
    pub fn mark_unsaved(&mut self, item_id: u32) {
        if let Some(entry) = self.store.get_mut(item_id) {
            entry.mark_unsaved();
        }
    }

    /// True when an item of the owner holds a change that was not handed out for writing yet.
    pub fn has_unsaved(&mut self, owner: u32) -> bool {
        let Some(ids) = self.owner_sets.get(&owner) else { return false };
        ids.iter().any(|id| self.store.get_mut(*id).is_some_and(|entry| entry.is_dirty()))
    }

    /// Original `UpdateItemCache`: flushes dirty items past their flush timeout, at most `limit` per call.
    pub fn collect_due_writes(&mut self, now: Instant, limit: usize) -> Vec<ItemWrite> {
        let mut writes = Vec::new();
        for item_id in self.store.keys() {
            if writes.len() >= limit {
                break;
            }
            if let Some(entry) = self.store.get_mut(item_id)
                && entry.is_flush_due(now)
                && let Some(item) = entry.take_for_flush(now)
            {
                writes.push(ItemWrite::for_value(item));
            }
        }
        writes
    }

    /// Original `UpdateItemCacheSet`: flushes every dirty item of an owner, keeping them cached.
    pub fn collect_owner_writes(&mut self, owner: u32, now: Instant) -> Vec<ItemWrite> {
        let ids: Vec<u32> = self.owner_sets.get(&owner).map(|set| set.iter().copied().collect()).unwrap_or_default();
        ids.into_iter()
            .filter_map(|id| self.store.get_mut(id).and_then(|entry| entry.take_for_flush(now).map(ItemWrite::for_value)))
            .collect()
    }

    /// Original `FlushItemCacheSet`: flushes and removes the owner's set and all its items.
    pub fn close_owner_set(&mut self, owner: u32, now: Instant) -> Vec<ItemWrite> {
        let Some(ids) = self.owner_sets.remove(&owner) else { return Vec::new() };
        ids.into_iter()
            .filter_map(|id| {
                let mut entry = self.store.remove(id)?;
                entry.take_for_flush(now).map(ItemWrite::for_value)
            })
            .collect()
    }

    /// Original character deletion: every cached item of the owner is deleted from SQL and forgotten.
    pub fn discard_owner_set(&mut self, owner: u32) -> Vec<ItemWrite> {
        let Some(ids) = self.owner_sets.remove(&owner) else { return Vec::new() };
        ids.into_iter()
            .filter_map(|id| self.store.remove(id))
            .filter(|entry| entry.value().vnum != 0)
            .map(|entry| ItemWrite::Delete(entry.value().id))
            .collect()
    }

    /// Flushes every dirty item (clean shutdown). Entries stay cached.
    pub fn collect_all_writes(&mut self, now: Instant) -> Vec<ItemWrite> {
        self.store
            .keys()
            .into_iter()
            .filter_map(|id| self.store.get_mut(id).and_then(|entry| entry.take_for_flush(now).map(ItemWrite::for_value)))
            .collect()
    }
}

#[cfg(test)]
#[path = "../../../../tests/unit/db/cache/item.rs"]
mod tests;
