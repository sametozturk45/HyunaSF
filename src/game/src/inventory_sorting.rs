//! Tidying the carried inventory: where everything lies after the "arrange automatically" button of the inventory
//! window (original `CHARACTER::SortInventory`, `do_sort_extra_inventory`).
//!
//! Pure: it gets the items as they lie and answers with the cells they go to; the character moves them
//! ([`crate::player_character::PlayerCharacter::sort_inventory`]).
//!
//! Deliberate differences from the original, which took every item out first and put them back one after another:
//! * An item that found no room behind the ones before it stayed out: it was gone until the next login. Here either
//!   everything has a place or nothing moves.
//! * It never looked back at a gap it had passed. Here every item takes the first cell it fits on, so the
//!   small ones fill the gaps the tall ones leave.
//! * Items of the same type came in any order (`std::sort` is not stable). Here the vnum decides, then the old place.

use std::cmp::Reverse;
use std::ops::Range;
use std::time::Duration;

use crate::inventory::{INVENTORY_COLUMNS, INVENTORY_PAGE_SIZE, NORMAL_CELL_COUNT};
use crate::special_inventory::SpecialInventoryKind;

/// The rest between two sortings (original `SetWaitTime(WAIT_SORT_INVENTORY, 10)`).
pub const SORT_REST: Duration = Duration::from_secs(10);
/// "Wait a few seconds..." (original line of `SortInventory`).
pub const SORT_REST_LINE: &str = "[LS;4025]";
/// The one order there is: by type (original `ESortInventoryType::SORT_BY_TYPE`).
pub const SORT_BY_TYPE: u8 = hyunasf_protocol::generated::constants::sort_inventory_type::SORT_BY_TYPE as u8;

/// One item that is to be sorted.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SortedItem {
    pub kind: u8,
    pub sub_type: u8,
    pub vnum: u32,
    /// Rows the item takes.
    pub size: u8,
    /// The carried cell its top lies in now.
    pub cell: u16,
}

/// The carried cells the command's first argument names (original `EStackInventoryType`): 0 the normal pages, 1 to 5
/// the special pages in their order, 6 HyunaSF's own costume pages. Anything else is the normal pages, as in the original.
pub fn cells_of_type(inventory_type: u8) -> Range<u16> {
    usize::from(inventory_type).checked_sub(1).and_then(|index| SpecialInventoryKind::ALL.get(index)).map_or(0..NORMAL_CELL_COUNT, |kind| kind.cells())
}

/// Where the items go: `(old cell, new cell)` for every one, sorted by type, sub type and vnum. `taken` are cells of
/// `cells` that something else covers. When the tall items do not fit in that order, the tallest go first; `None`
/// when there is no room that way either.
pub fn arrange(items: &[SortedItem], cells: Range<u16>, taken: &[u16]) -> Option<Vec<(u16, u16)>> {
    let mut ordered = items.to_vec();
    ordered.sort_by_key(|item| (item.kind, item.sub_type, item.vnum, item.cell));
    place(&ordered, cells.clone(), taken).or_else(|| {
        ordered.sort_by_key(|item| Reverse(item.size));
        place(&ordered, cells, taken)
    })
}

/// Lays the items down one after another, each on the first cell it fits on.
fn place(items: &[SortedItem], cells: Range<u16>, taken: &[u16]) -> Option<Vec<(u16, u16)>> {
    let mut is_free: Vec<bool> = cells.clone().map(|cell| !taken.contains(&cell)).collect();
    let index_of = |cell: u16| usize::from(cell - cells.start);
    items
        .iter()
        .map(|item| {
            let covered = |top: u16| (0..u16::from(item.size.max(1))).map(move |row| top + row * INVENTORY_COLUMNS);
            let is_room = |top: &u16| covered(*top).all(|cell| cell / INVENTORY_PAGE_SIZE == top / INVENTORY_PAGE_SIZE && cells.contains(&cell) && is_free[index_of(cell)]);
            let top = cells.clone().find(is_room)?;
            covered(top).for_each(|cell| is_free[index_of(cell)] = false);
            Some((item.cell, top))
        })
        .collect()
}

#[cfg(test)]
#[path = "../../../tests/unit/game/inventory_sorting.rs"]
mod tests;
