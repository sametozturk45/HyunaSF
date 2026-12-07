//! Cache of "my shop" price lists (original `CItemPriceListTableCache`).
//!
//! A price list remembers the prices a player set for item vnums in their private shop. Updates merge
//! into the stored list; a dirty list is written once its flush timeout passed, and only dirty lists are
//! ever dropped from the cache (clean ones stay, like in the original).

use hyunasf_protocol::generated::constants::SHOP_PRICELIST_MAX_NUM;
use hyunasf_protocol::generated::tables::{ItemPriceInfo, ItemPriceListTable};
use tokio::time::Instant;

use super::entry::CacheEntry;
use super::store::{EntryStore, MemoryEntryStore};

const MAX_ENTRIES: usize = SHOP_PRICELIST_MAX_NUM as usize;

/// Original `UpdateList` merge: the update comes first, then as many old entries (whose vnum the update
/// does not mention) as still fit.
pub fn merge_price_lists(current: &[ItemPriceInfo], update: &[ItemPriceInfo]) -> Vec<ItemPriceInfo> {
    let mut merged: Vec<ItemPriceInfo> = update.iter().take(MAX_ENTRIES).cloned().collect();
    let room = MAX_ENTRIES - merged.len();
    merged.extend(current.iter().filter(|old| !update.iter().any(|new| new.vnum == old.vnum)).take(room).cloned());
    merged
}

/// Builds the fixed-size wire table from a list of entries.
pub fn to_table(owner_id: u32, entries: &[ItemPriceInfo]) -> ItemPriceListTable {
    let mut table = ItemPriceListTable { owner_id, ..ItemPriceListTable::default() };
    for (slot, entry) in table.price_info.iter_mut().zip(entries) {
        *slot = entry.clone();
    }
    table.count = entries.len().min(MAX_ENTRIES) as u8;
    table
}

/// The used part of a wire table.
pub fn entries_of(table: &ItemPriceListTable) -> &[ItemPriceInfo] {
    &table.price_info[..usize::from(table.count).min(MAX_ENTRIES)]
}

pub struct PriceListCache {
    store: Box<dyn EntryStore<ItemPriceListTable>>,
    expire_seconds: u64,
}

impl PriceListCache {
    pub fn new(expire_seconds: u64) -> Self {
        Self { store: Box::<MemoryEntryStore<ItemPriceListTable>>::default(), expire_seconds }
    }

    pub fn contains(&mut self, owner_id: u32) -> bool {
        self.store.get_mut(owner_id).is_some()
    }

    /// Stores a list read from SQL (clean). Replaces an existing entry like the original `Put(.., true)`.
    pub fn insert_loaded(&mut self, owner_id: u32, entries: &[ItemPriceInfo], now: Instant) {
        let table = to_table(owner_id, entries);
        match self.store.get_mut(owner_id) {
            Some(entry) => entry.replace(table, false, now),
            None => self.store.insert(owner_id, CacheEntry::new(table, false, self.expire_seconds, now)),
        }
    }

    /// The cached list without refreshing its access time (original `Get(false)`).
    pub fn peek(&mut self, owner_id: u32) -> Option<ItemPriceListTable> {
        self.store.get_mut(owner_id).map(|entry| entry.peek().clone())
    }

    /// Merges an update into a cached list and marks it dirty. Returns false when the owner is not cached.
    pub fn update(&mut self, owner_id: u32, update: &[ItemPriceInfo], now: Instant) -> bool {
        let Some(entry) = self.store.get_mut(owner_id) else { return false };
        let merged = merge_price_lists(entries_of(entry.peek()), update);
        entry.modify(now, |table| *table = to_table(owner_id, &merged));
        true
    }

    /// Original `UpdateItemPriceListCache`: dirty lists past their flush timeout are written and dropped.
    pub fn collect_due(&mut self, now: Instant) -> Vec<ItemPriceListTable> {
        let mut writes = Vec::new();
        for owner_id in self.store.keys() {
            let due = self.store.get_mut(owner_id).is_some_and(|entry| entry.is_flush_due(now));
            if due && let Some(mut entry) = self.store.remove(owner_id) && let Some(table) = entry.take_for_flush(now) {
                writes.push(table.clone());
            }
        }
        writes
    }

    /// Flushes every dirty list (clean shutdown); entries stay cached.
    pub fn collect_all(&mut self, now: Instant) -> Vec<ItemPriceListTable> {
        self.store.keys().into_iter().filter_map(|id| self.store.get_mut(id).and_then(|entry| entry.take_for_flush(now).cloned())).collect()
    }
}

#[cfg(test)]
#[path = "../../../../tests/unit/db/cache/price_list.rs"]
mod tests;
