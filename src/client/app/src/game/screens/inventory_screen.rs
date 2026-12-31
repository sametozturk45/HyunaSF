//! The inventory window: the equipment pages (equipment, costumes, buffi) and the bag's pages.
//!
//! This is the old client's extended inventory (`uiinventory.py` loads `InventoryWindowEx.py`). Like the old
//! client it hides the window's own yang and won boxes; the money is shown by the money panel
//! ([`super::money_screen`]), which opens and closes with this window.
//!
//! The window shows the items of the inventory window (`INVENTORY`): the carried ones in the bag, one page at a
//! time, and the worn ones each in its own slot. The client numbers the worn items behind the original carried cells
//! (`c_Equipment_Start` = `INVENTORY_MAX_NUM`), which is how the server addresses them too. What the user does with
//! an item comes back as an [`InventoryRequest`]; the screen itself changes nothing: the server answers with the
//! items' new places.
//!
//! The buffi page stays empty: the original numbers the buffi's wear places over the slots of the worn dragon stones
//! (`WEAR_BUFFI_*` is 33 to 39, the stones' decks are 32 to 43), there is no buffi on the server, and what lies in
//! those cells are stones. They belong to the window of the dragon stones ([`super::dragon_soul_screen`]), which asks
//! before one is taken off; this window neither shows them nor takes anything done with them.
//!
//! An item that is new to the character stands out (the slot part's `item-mark`) until the pointer has been on
//! it; so does one that is switched on.
//!
//! The other carried cells belong to the special inventory
//! ([`super::special_inventory_screen`]), which the window's special inventory button opens. What the two windows have in
//! common, and what the user's doings with items mean, is in [`super::item_cells`].

use std::collections::HashSet;

use anyhow::Result;
use hyunasf_client::events::ItemPlace;
use hyunasf_protocol::generated::constants::{INVENTORY, INVENTORY_NORMAL_MAX_NUM, INVENTORY_PAGE_SIZE, WEAR_ARROW, WEAR_BELT, WEAR_BODY, WEAR_BUFFI_BODY, WEAR_BUFFI_HEAD, WEAR_BUFFI_RING_0, WEAR_BUFFI_RING_1, WEAR_BUFFI_RING_2, WEAR_BUFFI_SASH, WEAR_BUFFI_WEAPON, WEAR_COSTUME_ACCE, WEAR_COSTUME_BODY, WEAR_COSTUME_HAIR, WEAR_COSTUME_MOUNT, WEAR_COSTUME_WEAPON, WEAR_EAR, WEAR_FOOTS, WEAR_GLOVE, WEAR_HEAD, WEAR_NECK, WEAR_PENDANT, WEAR_SHIELD, WEAR_SHINING_ARMOR_1, WEAR_SHINING_ARMOR_2, WEAR_SHINING_WEAPON_1, WEAR_SHINING_WEAPON_2, WEAR_SHINING_WEAPON_3, WEAR_UNIQUE1, WEAR_UNIQUE2, WEAR_WEAPON, WEAR_WRIST};
use hyunasf_ui::{CellAddress, InterfaceEvent, ScreenHandle, ScreenRole};

use super::ThemedScreen;
pub use super::item_cells::{InventoryAction, InventoryItem, InventoryRequest};
use super::item_cells::{ItemPart, ItemWindow, ItemWindows, ShownItems, is_worn_cell, mark_chosen};
use crate::game::dragon_soul::is_worn_stone_place;
use crate::interface_host::InterfaceHost;
use crate::interface_theme::ScreenContract;

/// Name of the screen's theme files.
pub const SCREEN_NAME: &str = "inventory";
/// The buttons that choose the bag's page, first page first.
const BAG_PAGE_BUTTON_IDS: [&str; 4] = ["bag-page-1", "bag-page-2", "bag-page-3", "bag-page-4"];
/// The buttons that choose the equipment page, and the part each one shows. The theme has a fourth button and a
/// pendants part; the old client gives that button nothing to do and never shows the part, and so does this.
const EQUIPMENT_PAGE_BUTTON_IDS: [&str; 3] = ["equipment-page-1", "equipment-page-2", "equipment-page-3"];
const EQUIPMENT_PAGE_PANEL_IDS: [&str; 3] = ["equipment-panel", "costume-panel", "buffi-panel"];
const NEVER_SHOWN_PANEL_ID: &str = "pendants-panel";
const BAG_ID: &str = "bag";
/// Opens and closes the special inventory. A theme may leave it out. The old client opened it with the item mall's
/// storage button (`ClickMallButton`); here it has a button of its own (the user's choice, 2026-12-18).
const SPECIAL_INVENTORY_BUTTON_ID: &str = "special-inventory-button";
/// Opens and closes the mall, where bought items wait ([`super::storage_screen`]). A theme may leave it out.
const MALL_BUTTON_ID: &str = "mall-button";
/// Opens and closes the window of the dragon stones. A theme may leave it out.
const DRAGON_SOUL_BUTTON_ID: &str = "dragon-soul-button";
/// Opens and closes the wiki window (`ClickWiki`). A theme may leave it out.
const WIKI_BUTTON_ID: &str = "wiki-button";
/// Opens and closes the wardrobe, which the old client does not have. A theme may leave it out.
const WARDROBE_BUTTON_ID: &str = "wardrobe-button";
/// Has the server put the bag in order ([`SORT_COMMAND`]). A theme may leave it out.
const SORT_BUTTON_ID: &str = "sort-button";
/// What the sort button tells the server, as the old client's script does (`net.SendChatPacket`): the bag (page
/// group 0), by kind (order 0). The items come back with the usual item packets; the rules are in
/// `docs/game/phase4-game-service.md` "F4.30".
pub const SORT_COMMAND: &str = "/sort_extra_inventory 0 0";
/// Cells of one page of the bag, and how many carried cells the bag's pages have together; the ones behind them
/// are the special inventory's.
const BAG_PAGE_CELL_COUNT: u16 = INVENTORY_PAGE_SIZE as u16;
const BAG_CELL_COUNT: u16 = INVENTORY_NORMAL_MAX_NUM as u16;
/// The slot of every worn item the window shows: which wear place (`WEAR_*`) it is and the id of its part. The
/// parts are spread over the equipment pages; a hidden page's slots are simply not seen. A theme has to have all of
/// them, but the buffi's hold nothing: their cells are those of worn dragon stones ([`InventoryScreen::shows_cell`]).
const WORN_SLOTS: [(u32, &str); 31] = [
    (WEAR_BODY, "body"),
    (WEAR_HEAD, "head"),
    (WEAR_FOOTS, "shoes"),
    (WEAR_WRIST, "wrist"),
    (WEAR_WEAPON, "weapon"),
    (WEAR_NECK, "neck"),
    (WEAR_EAR, "ear"),
    (WEAR_UNIQUE1, "unique-1"),
    (WEAR_UNIQUE2, "unique-2"),
    (WEAR_ARROW, "arrow"),
    (WEAR_SHIELD, "shield"),
    (WEAR_BELT, "belt"),
    (WEAR_PENDANT, "pendant"),
    (WEAR_GLOVE, "glove"),
    (WEAR_COSTUME_BODY, "costume-body"),
    (WEAR_COSTUME_HAIR, "costume-hair"),
    (WEAR_COSTUME_MOUNT, "costume-mount"),
    (WEAR_COSTUME_ACCE, "costume-sash"),
    (WEAR_COSTUME_WEAPON, "costume-weapon"),
    (WEAR_SHINING_WEAPON_1, "shining-weapon-1"),
    (WEAR_SHINING_WEAPON_2, "shining-weapon-2"),
    (WEAR_SHINING_WEAPON_3, "shining-weapon-3"),
    (WEAR_SHINING_ARMOR_1, "shining-armor-1"),
    (WEAR_SHINING_ARMOR_2, "shining-armor-2"),
    (WEAR_BUFFI_BODY, "buffi-body"),
    (WEAR_BUFFI_HEAD, "buffi-head"),
    (WEAR_BUFFI_WEAPON, "buffi-weapon"),
    (WEAR_BUFFI_SASH, "buffi-sash"),
    (WEAR_BUFFI_RING_0, "buffi-ring-1"),
    (WEAR_BUFFI_RING_1, "buffi-ring-2"),
    (WEAR_BUFFI_RING_2, "buffi-ring-3"),
];
/// The window's own yang and won boxes, which the money panel replaces. A theme may leave them out.
const REPLACED_MONEY_PART_IDS: [&str; 4] = ["money-icon", "money-slot", "cheque-icon", "cheque-slot"];

pub struct InventoryScreen {
    handle: ScreenHandle,
    bag_page: usize,
    equipment_page: usize,
    items: ShownItems,
    /// The cells of the inventory window whose items lie on the table of a trade; they are dimmed.
    offered_cells: HashSet<u16>,
}

impl InventoryScreen {
    /// What a theme has to give this screen.
    pub fn contract() -> ScreenContract {
        ScreenContract { screen_name: SCREEN_NAME, required_ids: BAG_PAGE_BUTTON_IDS.iter().chain(&EQUIPMENT_PAGE_BUTTON_IDS).chain(&EQUIPMENT_PAGE_PANEL_IDS).chain(&[BAG_ID]).copied().chain(WORN_SLOTS.iter().map(|(_, id)| *id)).collect() }
    }

    /// Reads the screen from the theme in use; it starts hidden.
    pub fn open(host: &mut InterfaceHost) -> Result<Self> {
        let contract = Self::contract();
        let handle = host.open_screen(contract.screen_name, &contract.required_ids, ScreenRole::Window)?;
        host.desktop.set_shown(handle, false);
        let screen = Self { handle, bag_page: 0, equipment_page: 0, items: ShownItems::default(), offered_cells: HashSet::new() };
        screen.refresh(host);
        Ok(screen)
    }

    pub fn is_shown(&self, host: &InterfaceHost) -> bool {
        host.desktop.is_shown(self.handle)
    }

    /// Shows the window when it is hidden, hides it when it is shown.
    pub fn toggle(&self, host: &mut InterfaceHost) {
        host.desktop.set_shown(self.handle, !self.is_shown(host));
    }

    /// Whether `cell` of the inventory window is one this window shows: a cell of the bag or a worn item's. A worn
    /// dragon stone is not this window's, though its cell is also the wear place of something of the buffi.
    fn shows_cell(cell: u16) -> bool {
        cell < BAG_CELL_COUNT || (is_worn_cell(cell) && !is_worn_stone_place(ItemPlace { window: INVENTORY as u8, cell }))
    }

    /// Shows the ones of `items` that lie in this window's cells, and no others.
    pub fn set_items(&mut self, host: &mut InterfaceHost, items: &[InventoryItem]) {
        if self.items.set(items.iter().filter(|item| Self::shows_cell(item.cell)).cloned().collect()) {
            self.refresh(host);
        }
    }

    /// Dims the items of these cells of the inventory window: they lie on the table of a trade.
    pub fn set_offered_cells(&mut self, host: &mut InterfaceHost, cells: &HashSet<u16>) {
        if self.offered_cells != *cells {
            self.offered_cells.clone_from(cells);
            self.refresh(host);
        }
    }

    /// Makes the item in `cell` stand out as new to the character (`HighlightSlot`); a cell of another window is
    /// left alone.
    pub fn mark_new_item(&mut self, host: &mut InterfaceHost, cell: u16) {
        if Self::shows_cell(cell) && self.items.mark_new(cell) {
            self.refresh(host);
        }
    }

    /// The pointer is on the item at `address` (or on none): an item the user has looked at is no longer new
    /// (`OverInItem`).
    pub fn pointer_is_on_item(&mut self, host: &mut InterfaceHost, address: Option<CellAddress>) {
        let hovered_cell = address.and_then(|address| self.cell_at(host, address));
        if hovered_cell.is_some_and(|cell| self.items.look_at(cell)) {
            self.refresh(host);
        }
    }

    /// The cell of the inventory window that lies at `address`; `None` when that is no cell of this screen.
    /// Another screen asks this about an item that was carried from here onto it (the quick slot bar).
    pub fn cell_at(&self, host: &InterfaceHost, address: CellAddress) -> Option<u16> {
        self.as_item_windows().cell_at(host, address)
    }

    /// This window alone, as far as items are concerned.
    fn as_item_windows(&self) -> ItemWindows<'_> {
        ItemWindows::of([self as &dyn ItemWindow])
    }

    /// Acts on what the user did with the window itself (its buttons); events of other screens and what was
    /// done with items are left alone. Returns what has to happen for it, if anything.
    pub fn handle_own_event(&mut self, host: &mut InterfaceHost, event: &InterfaceEvent) -> Option<InventoryRequest> {
        let InterfaceEvent::ButtonClicked { screen, button } = event else { return None };
        let id = host.desktop.view((*screen == self.handle).then_some(self.handle)?).and_then(|view| view.id_of(*button)).map(str::to_owned)?;
        if id == SPECIAL_INVENTORY_BUTTON_ID {
            return Some(InventoryRequest::ToggleSpecialInventory);
        }
        if id == DRAGON_SOUL_BUTTON_ID {
            return Some(InventoryRequest::ToggleDragonSoul);
        }
        if id == MALL_BUTTON_ID {
            return Some(InventoryRequest::ToggleMall);
        }
        if id == WIKI_BUTTON_ID {
            return Some(InventoryRequest::ToggleWiki);
        }
        if id == WARDROBE_BUTTON_ID {
            return Some(InventoryRequest::ToggleWardrobe);
        }
        if id == SORT_BUTTON_ID {
            return Some(InventoryRequest::SortBag);
        }
        if let Some(page) = BAG_PAGE_BUTTON_IDS.iter().position(|button_id| *button_id == id) {
            self.bag_page = page;
        } else if let Some(page) = EQUIPMENT_PAGE_BUTTON_IDS.iter().position(|button_id| *button_id == id) {
            self.equipment_page = page;
        }
        self.refresh(host);
        None
    }

    /// Acts on something the user did, with this window as the only one that shows items; events of other
    /// screens are ignored. Returns what has to happen for it, if anything.
    pub fn handle_event(&mut self, host: &mut InterfaceHost, event: &InterfaceEvent) -> Option<InventoryRequest> {
        self.handle_own_event(host, event).or_else(|| self.as_item_windows().request_of(host, event))
    }
}

impl ItemWindow for InventoryScreen {
    fn handle(&self) -> ScreenHandle {
        self.handle
    }

    /// The bag, open at its page, and the slot of every worn item. The slots over the cells of worn dragon stones are
    /// left out, so that nothing can be put down on them either.
    fn item_parts(&self) -> Vec<ItemPart> {
        let bag = ItemPart { id: BAG_ID, first_cell: 0, cell_count: BAG_CELL_COUNT, first_shown_cell: self.bag_page as u16 * BAG_PAGE_CELL_COUNT };
        std::iter::once(bag).chain(WORN_SLOTS.into_iter().map(ItemPart::worn).filter(|part| Self::shows_cell(part.first_cell))).collect()
    }

    fn shown_items(&self) -> &ShownItems {
        &self.items
    }
}

impl ThemedScreen for InventoryScreen {
    fn refresh(&self, host: &mut InterfaceHost) {
        let Some(view) = host.desktop.view_mut(self.handle) else { return };
        mark_chosen(view, &BAG_PAGE_BUTTON_IDS, self.bag_page);
        mark_chosen(view, &EQUIPMENT_PAGE_BUTTON_IDS, self.equipment_page);
        for (index, id) in EQUIPMENT_PAGE_PANEL_IDS.iter().enumerate() {
            view.set_hidden(id, index != self.equipment_page);
        }
        view.set_hidden(NEVER_SHOWN_PANEL_ID, true);
        for id in REPLACED_MONEY_PART_IDS {
            view.set_hidden(id, true);
        }
        for part in self.item_parts() {
            self.items.write_part_dimming(view, part, |cell| self.offered_cells.contains(&cell));
        }
    }
}

#[cfg(test)]
#[path = "../../../../../../tests/unit/client/app/game/screens/inventory_screen.rs"]
mod tests;
