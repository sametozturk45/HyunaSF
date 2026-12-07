//! Handing out ids for new items (original `ITEM_MANAGER::GetNewID`): the db service gives every core a range of
//! item ids at boot; ids are taken from it in order.

use std::sync::Mutex;

use hyunasf_protocol::generated::tables::ItemIDRangeTable;

#[derive(Default)]
pub struct ItemIdAllocator {
    /// The next id and the last one of the range; `None` until the db service delivered the range.
    range: Mutex<Option<(u32, u32)>>,
}

impl ItemIdAllocator {
    /// Adopts the range of the boot packet. A range delivered again (a second boot) does not move the counter back.
    pub fn set_range(&self, range: &ItemIDRangeTable) {
        let mut current = self.range.lock().expect("item ids poisoned");
        if current.is_none() {
            *current = Some((range.usable_item_id_min.max(range.min), range.max));
        }
    }

    /// The next free id, or `None` when no range arrived yet or it is used up.
    pub fn allocate(&self) -> Option<u32> {
        let mut current = self.range.lock().expect("item ids poisoned");
        let (next, last) = (*current)?;
        if next > last {
            return None;
        }
        *current = Some((next + 1, last));
        Some(next)
    }
}

#[cfg(test)]
#[path = "../../../tests/unit/game/item_ids.rs"]
mod tests;
