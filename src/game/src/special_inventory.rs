//! The special pages of the carried inventory: the cells behind the normal pages, sorted into kinds that each
//! take only their own items (original `ENABLE_INVENTORY_EXTEND`: `TItemPos::IsBookInventory` and its like in
//! `length.h`, `CItem::IsItemBook` and its like in `item.cpp`, the checks in `CHARACTER::MoveItem`).
//!
//! The costume pages are HyunaSF's own (the user's wish of 2026-12-27); their cells lie behind the worn ones
//! ([`hyunasf_protocol::carried_cells`]).

use hyunasf_protocol::carried_cells::INVENTORY_COSTUME_START;
use hyunasf_protocol::generated::constants::{
    INVENTORY_BOOK_START, INVENTORY_CHEST_START, INVENTORY_SPECIAL_PAGE_NUM, INVENTORY_STONE_START, INVENTORY_SWITCHER_START, INVENTORY_UPGRADE_START, ITEM_COSTUME, ITEM_GIFTBOX, ITEM_MATERIAL, ITEM_METIN, ITEM_SKILLBOOK, ITEM_USE,
    MATERIAL_LEATHER, METIN_NORMAL, USE_ADD_ATTRIBUTE, USE_ADD_ATTRIBUTE2, USE_CHANGE_ATTRIBUTE, USE_CHANGE_COSTUME_ATTR, USE_RESET_COSTUME_ATTR,
};
use hyunasf_protocol::generated::tables::ItemTable;

/// Items that count as books although the item table does not call them skill books: the books of the
/// supporting skills, soul stones, exorcism scrolls and the like (original `CItem::IsItemBook`).
const BOOK_VNUMS: [u32; 23] = [50060, 50061, 50062, 50301, 50302, 50303, 50304, 50305, 50306, 50311, 50312, 50313, 50314, 50315, 50316, 50513, 50600, 71094, 71001, 70102, 39008, 39030, 80031];
/// Items that count as upgrade items although they are no upgrade material by their type (original
/// `CItem::IsItemUpgrade`).
const UPGRADE_ITEM_VNUMS: [u32; 8] = [27992, 27993, 27994, 27799, 30331, 71175, 30324, 30319];
/// Items that count as chests although they are no gift box by their type (original `CItem::IsItemChest`).
const CHEST_VNUMS: [u32; 2] = [27987, 55002];

/// What a run of special pages keeps.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SpecialInventoryKind {
    Books,
    Stones,
    UpgradeItems,
    Chests,
    /// The items that add and change the bonuses of an item (the original's "switcher" pages).
    BonusChangers,
    /// Everything worn over the gear: clothes, hair, mounts, sashes and weapon costumes.
    Costumes,
}

impl SpecialInventoryKind {
    pub const ALL: [Self; 6] = [Self::Books, Self::Stones, Self::UpgradeItems, Self::Chests, Self::BonusChangers, Self::Costumes];

    /// The carried cell the kind's first page starts at; its pages end `INVENTORY_SPECIAL_PAGE_NUM` cells later.
    pub fn first_cell(self) -> u16 {
        (match self {
            Self::Books => INVENTORY_BOOK_START,
            Self::Stones => INVENTORY_STONE_START,
            Self::UpgradeItems => INVENTORY_UPGRADE_START,
            Self::Chests => INVENTORY_CHEST_START,
            Self::BonusChangers => INVENTORY_SWITCHER_START,
            Self::Costumes => INVENTORY_COSTUME_START,
        }) as u16
    }

    /// The kind whose pages hold the carried cell `cell`; `None` for a cell of the normal pages (and for one
    /// the inventory does not have).
    pub fn of_cell(cell: u16) -> Option<Self> {
        Self::ALL.into_iter().find(|kind| kind.cells().contains(&cell))
    }

    /// The carried cells of the kind's pages.
    pub fn cells(self) -> std::ops::Range<u16> {
        self.first_cell()..self.first_cell() + INVENTORY_SPECIAL_PAGE_NUM as u16
    }

    /// The kind whose pages items like `proto` are kept on; `None` for an item of the normal pages.
    pub fn of_item(proto: &ItemTable) -> Option<Self> {
        Self::ALL.into_iter().find(|kind| kind.takes(proto))
    }

    /// Whether items like `proto` belong on the kind's pages.
    pub fn takes(self, proto: &ItemTable) -> bool {
        let (kind, sub_type) = (u32::from(proto.kind), u32::from(proto.sub_type));
        match self {
            Self::Books => kind == ITEM_SKILLBOOK || BOOK_VNUMS.contains(&proto.vnum),
            Self::Stones => kind == ITEM_METIN && sub_type == METIN_NORMAL,
            Self::UpgradeItems => (kind == ITEM_MATERIAL && sub_type == MATERIAL_LEATHER) || UPGRADE_ITEM_VNUMS.contains(&proto.vnum),
            Self::Chests => kind == ITEM_GIFTBOX || CHEST_VNUMS.contains(&proto.vnum),
            Self::BonusChangers => kind == ITEM_USE && [USE_CHANGE_ATTRIBUTE, USE_ADD_ATTRIBUTE, USE_ADD_ATTRIBUTE2, USE_RESET_COSTUME_ATTR, USE_CHANGE_COSTUME_ATTR].contains(&sub_type),
            Self::Costumes => kind == ITEM_COSTUME,
        }
    }
}

/// Whether an item like `proto` may lie in the carried cell `cell`: any item on the normal pages, only the
/// right kind on the special ones. An item the item table does not know (`None`) stays off the special pages.
pub fn cell_takes(cell: u16, proto: Option<&ItemTable>) -> bool {
    match SpecialInventoryKind::of_cell(cell) {
        None => true,
        Some(kind) => proto.is_some_and(|proto| kind.takes(proto)),
    }
}

#[cfg(test)]
#[path = "../../../tests/unit/game/special_inventory.rs"]
mod tests;
