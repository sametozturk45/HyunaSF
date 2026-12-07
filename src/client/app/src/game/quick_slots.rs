//! The quick slot bar as the server keeps it for the played character (pure): which slot points at what, and how
//! the bar's pages map onto those slots.
//!
//! The bar shows [`QUICK_SLOTS_PER_PAGE`] slots at a time and has [`QUICK_SLOT_PAGE_COUNT`] pages of them; a slot
//! *of the page* (0 to 7, what the keys and the screen talk about) is the *position* `page * 8 + slot` of the
//! server's table (`CPythonPlayer::LocalQuickSlotIndexToGlobalQuickSlotIndex`). The client changes nothing here
//! by itself: it asks the server and shows what the server answers.

use hyunasf_client::events::QuickSlotContent;

/// Slots the bar shows at a time (`QUICKSLOT_MAX_COUNT_PER_LINE`).
pub const QUICK_SLOTS_PER_PAGE: usize = 8;
/// Pages of the bar (`QUICKSLOT_MAX_LINE`).
pub const QUICK_SLOT_PAGE_COUNT: usize = 4;
/// Slots the bar can reach (`QUICKSLOT_MAX_COUNT`); the server's table is a little longer and its tail unused.
pub const QUICK_SLOT_COUNT: usize = QUICK_SLOTS_PER_PAGE * QUICK_SLOT_PAGE_COUNT;

/// The position in the server's table of the slot `slot_of_page` of `page`; `None` for a slot or page the bar
/// does not have.
pub fn position_of(page: usize, slot_of_page: usize) -> Option<u8> {
    (page < QUICK_SLOT_PAGE_COUNT && slot_of_page < QUICK_SLOTS_PER_PAGE).then(|| (page * QUICK_SLOTS_PER_PAGE + slot_of_page) as u8)
}

/// The page `steps` pages after `page` (before it, for a negative number), around the ends
/// (`CPythonPlayer::SetQuickPage`).
pub fn page_after(page: usize, steps: i32) -> usize {
    (page as i32 + steps).rem_euclid(QUICK_SLOT_PAGE_COUNT as i32) as usize
}

/// What every slot of the bar holds, as last told by the server.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct QuickSlotTable {
    slots: [Option<QuickSlotContent>; QUICK_SLOT_COUNT],
}

impl QuickSlotTable {
    /// What the slot at `position` holds; `None` for an empty one and for a position the bar does not reach.
    pub fn content(&self, position: u8) -> Option<QuickSlotContent> {
        self.slots.get(usize::from(position)).copied().flatten()
    }

    /// The slot at `position` holds `content` now (nothing for `None`). Returns whether that changed anything.
    pub fn set(&mut self, position: u8, content: Option<QuickSlotContent>) -> bool {
        match self.slots.get_mut(usize::from(position)) {
            Some(slot) if *slot != content => {
                *slot = content;
                true
            }
            _ => false,
        }
    }

    /// Two slots change places. Returns whether that changed anything.
    pub fn swap(&mut self, first: u8, second: u8) -> bool {
        let (first, second) = (usize::from(first), usize::from(second));
        if first >= QUICK_SLOT_COUNT || second >= QUICK_SLOT_COUNT || self.slots[first] == self.slots[second] {
            return false;
        }
        self.slots.swap(first, second);
        true
    }

    /// The first empty slot of `page`, as a slot of the page (`RequestAddToEmptyLocalQuickSlot`).
    pub fn first_empty_slot_of_page(&self, page: usize) -> Option<usize> {
        (0..QUICK_SLOTS_PER_PAGE).find(|slot_of_page| position_of(page, *slot_of_page).is_some_and(|position| self.content(position).is_none()))
    }
}

#[cfg(test)]
#[path = "../../../../../tests/unit/client/app/game/quick_slots.rs"]
mod tests;
