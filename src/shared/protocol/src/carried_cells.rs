//! The cells of the inventory window that HyunaSF adds behind the original ones: the special pages of the costumes.
//! Written by hand: the original kept costumes among everything else.
//!
//! The original fills the window without a gap: the carried cells (`0..INVENTORY_MAX_NUM`), then the worn cells and
//! the belt (up to `INVENTORY_AND_EQUIP_SLOT_MAX`). The added pages come after all of them, so that no original cell
//! moves. They start on the next full page, because whoever works with pages (server, client, tools) finds the page
//! of a cell by dividing it by `INVENTORY_PAGE_SIZE`.

use std::ops::Range;

use crate::generated::constants::{INVENTORY_AND_EQUIP_SLOT_MAX, INVENTORY_MAX_NUM, INVENTORY_PAGE_SIZE, INVENTORY_SPECIAL_PAGE_NUM};

/// The first cell of the costume pages. Items are stored with their cell: moving it would lose the stored costumes.
pub const INVENTORY_COSTUME_START: u32 = INVENTORY_AND_EQUIP_SLOT_MAX.div_ceil(INVENTORY_PAGE_SIZE) * INVENTORY_PAGE_SIZE;
/// The cell behind the last one of the costume pages (as many pages as every special kind has).
pub const INVENTORY_COSTUME_END: u32 = INVENTORY_COSTUME_START + INVENTORY_SPECIAL_PAGE_NUM;

/// The cells of the inventory window that stand for what is worn (the belt's cells included).
pub const WORN_CELLS: Range<u32> = INVENTORY_MAX_NUM..INVENTORY_AND_EQUIP_SLOT_MAX;

/// Whether an item in this cell of the inventory window is carried (in the bag or on a special page), not worn.
pub fn is_carried_cell(cell: u16) -> bool {
    let cell = u32::from(cell);
    cell < INVENTORY_MAX_NUM || (INVENTORY_COSTUME_START..INVENTORY_COSTUME_END).contains(&cell)
}

#[cfg(test)]
#[path = "../../../../tests/unit/shared/protocol/carried_cells.rs"]
mod tests;
