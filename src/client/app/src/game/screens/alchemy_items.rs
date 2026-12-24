//! The items the two alchemy windows deal with: the dragon stones, worn or not, and what is used on them. They lie in
//! two windows of the server (the inventory and the stone inventory), so here an item is known by its whole place.

use hyunasf_client::events::ItemPlace;

use super::item_cells::InventoryItem;
use crate::game::dragon_soul::AlchemyRole;
use crate::game::dragon_soul_refinement::RefinementItem;

/// An item that is something to the alchemy.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AlchemyItem {
    pub place: ItemPlace,
    pub role: AlchemyRole,
    /// How it is shown; its cell is the one of `place`.
    pub shown: InventoryItem,
}

/// All of them.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct AlchemyItems {
    items: Vec<AlchemyItem>,
}

impl AlchemyItems {
    pub fn new(items: Vec<AlchemyItem>) -> Self {
        Self { items }
    }

    pub fn iter(&self) -> impl Iterator<Item = &AlchemyItem> {
        self.items.iter()
    }

    pub fn at(&self, place: ItemPlace) -> Option<&AlchemyItem> {
        self.items.iter().find(|item| item.place == place)
    }

    /// What the item at `place` is to the alchemy; nothing for a place with another item or none.
    pub fn role_at(&self, place: ItemPlace) -> AlchemyRole {
        self.at(place).map_or(AlchemyRole::Other, |item| item.role)
    }

    /// The item at `place` as the refining window takes it.
    pub fn refinement_item(&self, place: ItemPlace) -> RefinementItem {
        self.at(place).map_or(RefinementItem { place, vnum: 0, role: AlchemyRole::Other }, |item| RefinementItem { place, vnum: item.shown.vnum, role: item.role })
    }
}
