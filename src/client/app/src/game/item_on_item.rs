//! What an item does when it is put down on another item (`uiinventory.py`
//! `__DropSrcItemToDestItemInInventory`): most are simply moved there, some are used on the other one.
//!
//! Only the item that is put down is looked at here. Whether the other one can take it (a weapon that cannot be
//! refined further, an armor without a free socket) the old client checks before asking the server; this client
//! leaves that to the server, which checks it anyway and says in the chat what cannot be done.

use hyunasf_assets::formats::character::item_catalog::ItemEntry;
use hyunasf_protocol::generated::constants::{
    ITEM_FLAG_APPLICABLE, ITEM_METIN, ITEM_TREASURE_KEY, ITEM_USE, USE_ADD_ACCESSORY_SOCKET, USE_ADD_ATTRIBUTE, USE_ADD_ATTRIBUTE2, USE_CHANGE_ATTRIBUTE, USE_CHANGE_COSTUME_ATTR, USE_CLEAN_SOCKET, USE_DELETE_ATTR_COSTUME, USE_DETACHMENT, USE_PUT_INTO_ACCESSORY_SOCKET, USE_PUT_INTO_BELT_SOCKET,
    USE_PUT_INTO_RING_SOCKET, USE_TUNING,
};

/// The item that takes the look of one item over to another (the change look scroll).
const LOOK_TRANSFER_VNUM: u32 = 72325;
/// Scrolls that are used on items whatever their kind says (`ENABLE_SELF_STACK_SCROLLS`).
const SCROLL_VNUMS_USED_ON_ITEMS: [u32; 4] = [71051, 71052, 71084, 71085];
/// The kinds of usable items that are used on another item (`USE_TYPE_TUPLE`).
const KINDS_USED_ON_ITEMS: [u32; 8] = [USE_CLEAN_SOCKET, USE_CHANGE_ATTRIBUTE, USE_ADD_ATTRIBUTE, USE_ADD_ATTRIBUTE2, USE_ADD_ACCESSORY_SOCKET, USE_PUT_INTO_ACCESSORY_SOCKET, USE_PUT_INTO_BELT_SOCKET, USE_PUT_INTO_RING_SOCKET];
/// The kinds that change the bonuses of costumes; they are used on items too.
const COSTUME_BONUS_KINDS: std::ops::RangeInclusive<u32> = USE_CHANGE_COSTUME_ATTR..=USE_DELETE_ATTR_COSTUME;

/// What an item does to the item it is put down on.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum EffectOnItems {
    /// Nothing: the item is moved (stacked onto its like, or the two change places).
    #[default]
    None,
    /// A refine scroll: used on the other item, but stacked onto another scroll of its own kind.
    Refines,
    /// A stone: set into the other item once the user agrees.
    SetsStone,
    /// A scroll that takes the stones out of the other item once the user agrees.
    RemovesStones,
    /// Used on the other item without further ado (a key, a bonus changer, a jewel for an accessory...).
    Applies,
}

/// What the item `entry` does to an item it is put down on.
pub fn effect_on_items(entry: &ItemEntry) -> EffectOnItems {
    let (item_type, sub_type) = (u32::from(entry.details.item_type), u32::from(entry.details.sub_type));
    let is_usable = item_type == ITEM_USE;
    if entry.vnum == LOOK_TRANSFER_VNUM {
        EffectOnItems::Applies
    } else if is_usable && sub_type == USE_TUNING {
        EffectOnItems::Refines
    } else if item_type == ITEM_METIN {
        EffectOnItems::SetsStone
    } else if is_usable && sub_type == USE_DETACHMENT {
        EffectOnItems::RemovesStones
    } else if item_type == ITEM_TREASURE_KEY || entry.details.flags & ITEM_FLAG_APPLICABLE != 0 || (is_usable && (KINDS_USED_ON_ITEMS.contains(&sub_type) || COSTUME_BONUS_KINDS.contains(&sub_type))) || SCROLL_VNUMS_USED_ON_ITEMS.contains(&entry.vnum) {
        EffectOnItems::Applies
    } else {
        EffectOnItems::None
    }
}

#[cfg(test)]
#[path = "../../../../../tests/unit/client/app/game/item_on_item.rs"]
mod tests;
