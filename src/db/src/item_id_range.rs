//! Item id ranges: every game core creates items with ids from its own range, so ids never collide
//! (port of `CItemIDRangeManager`, plus the range bookkeeping of `CPeer`).
//!
//! The id space `1..MAX_ITEM_ID` is cut into [`RANGE_SIZE`] sized ranges. A range is only offered when
//! at least [`MINIMUM_REMAINING_IDS`] ids are still free in it. The db keeps one range of its own
//! (`ITEM_ID_RANGE`) and hands out two to each core at boot: a working range and a spare.
//!
//! DEVIATION: the original collision check returned `true` for "no collision" and the caller read it as
//! "has collision", which discards nearly every range as soon as any peer exists. The intended rule
//! is implemented: a range is handed out only if it overlaps no peer's working or spare range.

use std::collections::VecDeque;
use std::sync::Mutex;

use hyunasf_protocol::generated::tables::ItemIDRangeTable;
use sqlx::MySqlPool;
use tracing::{error, info};

/// Highest item id the protocol can carry (`cs_dwMaxItemID`).
const MAX_ITEM_ID: u32 = 4_290_000_000;
const RANGE_SIZE: u32 = 10_000_000;
const MINIMUM_REMAINING_IDS: u32 = 10_000;

/// A range counts as empty ("not set") when any field is zero.
pub fn is_set(range: &ItemIDRangeTable) -> bool {
    range.min != 0 && range.max != 0 && range.usable_item_id_min != 0
}

/// Do two id ranges share any id? (Touching at an end point does not count.)
pub fn overlaps(first: &ItemIDRangeTable, second: &ItemIDRangeTable) -> bool {
    first.min < second.max && first.max > second.min
}

/// The range the db itself creates items from (original `m_itemRange`, `GainItemID`): used for items the db
/// makes on its own, such as delivered awards.
#[derive(Default)]
pub struct OwnItemIds {
    range: Mutex<ItemIDRangeTable>,
}

impl OwnItemIds {
    /// Installs the range built at startup.
    pub fn initialize(&self, range: ItemIDRangeTable) {
        *self.range.lock().expect("own item id range poisoned") = range;
    }

    /// Next unused id, or `None` once the range is exhausted (original "UNIQUE ID OVERFLOW").
    pub fn next_id(&self) -> Option<u32> {
        let mut range = self.range.lock().expect("own item id range poisoned");
        if range.usable_item_id_min == 0 || range.usable_item_id_min > range.max {
            return None;
        }
        let id = range.usable_item_id_min;
        range.usable_item_id_min += 1;
        Some(id)
    }
}

pub struct ItemIdRangeAllocator {
    pool: MySqlPool,
    table_postfix: String,
    /// Free ranges, oldest first.
    available: Mutex<VecDeque<ItemIDRangeTable>>,
}

impl ItemIdRangeAllocator {
    /// An allocator with no ranges yet; call [`Self::build`] once the database is reachable.
    pub fn new(pool: MySqlPool, table_postfix: String) -> Self {
        Self { pool, table_postfix, available: Mutex::new(VecDeque::new()) }
    }

    /// (Re)builds the range list from the `item` table, skipping ranges inside the db's own range.
    pub async fn build(&self, own_range: (u32, u32)) -> Result<(), sqlx::Error> {
        let mut ranges = VecDeque::new();
        let mut index = 0u32;
        loop {
            let min = RANGE_SIZE * (index + 1) + 1;
            let max = RANGE_SIZE * (index + 2);
            if max == MAX_ITEM_ID {
                break;
            }
            index += 1;
            if own_range.0 <= min && own_range.1 >= max {
                continue;
            }
            if let Some(range) = self.build_range(min, max).await? {
                ranges.push_back(range);
            }
        }
        info!(ranges = ranges.len(), "item id ranges built");
        *self.available.lock().expect("item id ranges poisoned") = ranges;
        Ok(())
    }

    /// Port of `BuildRange`: where does the free part of `min..=max` start, and is enough left?
    pub async fn build_range(&self, min: u32, max: u32) -> Result<Option<ItemIDRangeTable>, sqlx::Error> {
        let table = format!("item{}", self.table_postfix);
        let highest: Option<i64> = sqlx::query_scalar(&format!("SELECT CAST(MAX(id) AS SIGNED) FROM {table} WHERE id >= ? AND id <= ?"))
            .bind(min)
            .bind(max)
            .fetch_one(&self.pool)
            .await?;
        let first_free = match highest.unwrap_or(0) {
            0 => min,
            highest => highest as u32 + 1,
        };
        if max < first_free || max - first_free < MINIMUM_REMAINING_IDS {
            return Ok(None);
        }
        let used: i64 = sqlx::query_scalar(&format!("SELECT COUNT(*) FROM {table} WHERE id >= ? AND id <= ?")).bind(first_free).bind(max).fetch_one(&self.pool).await?;
        if used > 0 {
            error!(first_free, max, "item id range has items above its highest id, not used");
            return Ok(None);
        }
        Ok(Some(ItemIDRangeTable { min, max, usable_item_id_min: first_free }))
    }

    /// The range the db itself creates items from (`ITEM_ID_RANGE`).
    pub async fn build_own_range(&self, min: u32, max: u32) -> Result<ItemIDRangeTable, sqlx::Error> {
        Ok(self.build_range(min, max).await?.unwrap_or_default())
    }

    /// Hands out the oldest range that overlaps none of `in_use`. Exhaustion yields an all-zero range
    /// (and an error log), exactly like the original.
    pub fn acquire(&self, in_use: &[ItemIDRangeTable]) -> ItemIDRangeTable {
        let mut available = self.available.lock().expect("item id ranges poisoned");
        while let Some(candidate) = available.pop_front() {
            if !in_use.iter().any(|used| is_set(used) && overlaps(used, &candidate)) {
                return candidate;
            }
        }
        error!("item id range: NO MORE ITEM ID RANGE");
        ItemIDRangeTable::default()
    }

    /// Takes a range back (a core left): its start is recomputed from the `item` table first.
    pub async fn give_back(&self, range: &ItemIDRangeTable) -> Result<(), sqlx::Error> {
        if !is_set(range) {
            return Ok(());
        }
        if let Some(rebuilt) = self.build_range(range.min, range.max).await? {
            self.available.lock().expect("item id ranges poisoned").push_back(rebuilt);
        }
        Ok(())
    }

    pub fn available_count(&self) -> usize {
        self.available.lock().expect("item id ranges poisoned").len()
    }
}

#[cfg(test)]
#[path = "../../../tests/unit/db/item_id_range.rs"]
mod tests;
