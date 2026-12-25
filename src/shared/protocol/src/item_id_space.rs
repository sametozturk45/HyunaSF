//! How the item ids are shared out between everybody who makes items. Written by hand: the original knew only its
//! servers (`CItemIDRangeManager`, `cs_dwMaxItemID`), HyunaSF also has tools that give items.
//!
//! The db service cuts the ids below [`MAX_ITEM_ID`] into ranges and hands them to the game cores; the part named
//! [`TOOL_ITEM_IDS`] is never handed out. A new item of the tools (`hyunasf-tools manage`, the ToolKit) that is written
//! into the database directly gets its id from there, so it can never meet an id a running server gives out.

use std::ops::RangeInclusive;

use crate::generated::tables::ItemIDRangeTable;

/// Highest item id the protocol can carry (original `cs_dwMaxItemID`).
pub const MAX_ITEM_ID: u32 = 4_290_000_000;

/// The ids that belong to the tools. No server counter may enter this range.
pub const TOOL_ITEM_IDS: RangeInclusive<u32> = 4_280_000_001..=4_289_999_999;

/// Whether a range of a server counter shares an id with [`TOOL_ITEM_IDS`]. Both ends of `range` are ids it gives out.
pub fn touches_tool_ids(range: &ItemIDRangeTable) -> bool {
    range.min <= *TOOL_ITEM_IDS.end() && range.max >= *TOOL_ITEM_IDS.start()
}

#[cfg(test)]
#[path = "../../../../tests/unit/shared/protocol/item_id_space.rs"]
mod tests;
