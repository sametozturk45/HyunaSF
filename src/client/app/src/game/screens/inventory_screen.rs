//! The inventory window: the equipment pages (equipment, costumes, buffi) and the bag's pages.
//!
//! This is the old client's extended inventory (`uiinventory.py` loads `InventoryWindowEx.py`). Like the old
//! client it hides the window's own yang and won boxes; the money is shown by the money panel
//! ([`super::money_screen`]), which opens and closes with this window.
//!
//! The window shows the items of the inventory window (`INVENTORY`): the carried ones in the bag, one page at a
//! time, and the worn ones each in its own slot. The client numbers the worn items behind the carried cells
//! (`c_Equipment_Start` = `INVENTORY_MAX_NUM`), which is how the server addresses them too. What the user does with
//! an item comes back as an [`InventoryRequest`]; the screen itself changes nothing: the server answers with the
//! items' new places.
//!
//! An item that is new to the character stands out (the slot part's `item-mark`) until the pointer has been on
//! it; so does one that is switched on.

use std::collections::HashSet;

use anyhow::Result;
use hyunasf_protocol::generated::constants::{INVENTORY_MAX_NUM, INVENTORY_PAGE_SIZE, WEAR_ARROW, WEAR_BELT, WEAR_BODY, WEAR_BUFFI_BODY, WEAR_BUFFI_HEAD, WEAR_BUFFI_RING_0, WEAR_BUFFI_RING_1, WEAR_BUFFI_RING_2, WEAR_BUFFI_SASH, WEAR_BUFFI_WEAPON, WEAR_COSTUME_ACCE, WEAR_COSTUME_BODY, WEAR_COSTUME_HAIR, WEAR_COSTUME_MOUNT, WEAR_COSTUME_WEAPON, WEAR_EAR, WEAR_FOOTS, WEAR_GLOVE, WEAR_HEAD, WEAR_NECK, WEAR_PENDANT, WEAR_SHIELD, WEAR_SHINING_ARMOR_1, WEAR_SHINING_ARMOR_2, WEAR_SHINING_WEAPON_1, WEAR_SHINING_WEAPON_2, WEAR_SHINING_WEAPON_3, WEAR_UNIQUE1, WEAR_UNIQUE2, WEAR_WEAPON, WEAR_WRIST};
use hyunasf_ui::{CellAddress, InterfaceEvent, ScreenHandle, ScreenRole, ScreenView, SlotItem, TooltipLine};

use super::ThemedScreen;
use super::item_use_question::ItemUseQuestionKind;
use crate::game::item_on_item::EffectOnItems;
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
/// Cells of one page of the bag, and the cell of the inventory window the worn items start at.
const BAG_PAGE_CELL_COUNT: u16 = INVENTORY_PAGE_SIZE as u16;
const FIRST_WORN_CELL: u16 = INVENTORY_MAX_NUM as u16;
/// The slot of every worn item the window shows: which wear place (`WEAR_*`) it is and the id of its part. The
/// parts are spread over the equipment pages; a hidden page's slots are simply not seen.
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

/// An item of the inventory window as the window shows it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InventoryItem {
    /// The cell of the inventory window it lies in (its top cell); worn items come after the carried cells.
    pub cell: u16,
    pub vnum: u32,
    pub icon_path: String,
    /// How many cells it is high.
    pub height_cells: u32,
    /// How many there are in the stack.
    pub count: u16,
    /// What the item's tooltip says (`game::item_tooltip`).
    pub tooltip: Vec<TooltipLine>,
    /// What the item does to an item it is put down on.
    pub effect_on_items: EffectOnItems,
    /// The item is working right now (a potion that refills by itself and is switched on).
    pub is_switched_on: bool,
}

/// What the user asks for with an item; cells are cells of the inventory window.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum InventoryAction {
    /// Wear it, take it off, drink it: whatever the item does.
    UseItem { cell: u16 },
    /// Move `count` of the stack (zero: all of it).
    MoveItem { from: u16, to: u16, count: u16 },
    /// Use the item at `from` on the item at `to` (a refine scroll on a sword).
    UseItemOnItem { from: u16, to: u16 },
    /// Throw `count` of the stack onto the ground at the character's feet.
    DropItem { cell: u16, count: u16 },
    /// Throw the item away for good.
    DestroyItem { cell: u16 },
}

/// What has to happen for something the user did with an item.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum InventoryRequest {
    /// The server can be asked at once.
    Act(InventoryAction),
    /// The carried item of this cell was put down on the world: the user has to say first whether it is to be
    /// thrown onto the ground, destroyed or kept ([`super::item_drop_question`]). `count` of the stack when the
    /// user carried only a part of it.
    ConfirmDrop { cell: u16, count: Option<u16> },
    /// The item at `from` was put down on the item at `to`, which it would change for good: the user has to
    /// agree first ([`super::item_use_question`]).
    ConfirmUseOnItem { from: u16, to: u16, question: ItemUseQuestionKind },
    /// The user wants a part of the stack in `cell`, which they clicked at `address`: they have to say how many
    /// ([`super::item_split_question`]).
    AskStackPart { address: CellAddress, cell: u16 },
    /// A worn item was put down on the world; it cannot be thrown away while it is worn.
    RefuseWornDrop,
}

/// A part of the window that holds items, and the cell of the inventory window its first cell is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct ItemPart {
    id: &'static str,
    first_cell: u16,
    cell_count: u16,
}

impl ItemPart {
    fn worn((wear_place, id): (u32, &'static str)) -> Self {
        Self { id, first_cell: FIRST_WORN_CELL + wear_place as u16, cell_count: 1 }
    }

    fn is_worn(&self) -> bool {
        self.first_cell >= FIRST_WORN_CELL
    }

    fn holds(&self, cell: u16) -> bool {
        (self.first_cell..self.first_cell + self.cell_count).contains(&cell)
    }
}

pub struct InventoryScreen {
    handle: ScreenHandle,
    bag_page: usize,
    equipment_page: usize,
    items: Vec<InventoryItem>,
    /// The cells whose items are new to the character and have not had the pointer on them yet.
    new_item_cells: HashSet<u16>,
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
        let screen = Self { handle, bag_page: 0, equipment_page: 0, items: Vec::new(), new_item_cells: HashSet::new() };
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

    /// Shows these items, and no others.
    pub fn set_items(&mut self, host: &mut InterfaceHost, items: Vec<InventoryItem>) {
        if self.items != items {
            self.items = items;
            // An item that left its cell takes its newness along.
            self.new_item_cells.retain(|cell| self.items.iter().any(|item| item.cell == *cell));
            self.refresh(host);
        }
    }

    /// Makes the item in `cell` stand out as new to the character (`HighlightSlot`).
    pub fn mark_new_item(&mut self, host: &mut InterfaceHost, cell: u16) {
        if self.new_item_cells.insert(cell) {
            self.refresh(host);
        }
    }

    /// The pointer is on the item at `address` (or on none): an item the user has looked at is no longer new
    /// (`OverInItem`).
    pub fn pointer_is_on_item(&mut self, host: &mut InterfaceHost, address: Option<CellAddress>) {
        let hovered_cell = address.and_then(|address| self.inventory_cell_of(host, address)).map(|(_, cell)| cell);
        if hovered_cell.is_some_and(|cell| self.new_item_cells.remove(&cell)) {
            self.refresh(host);
        }
    }

    fn item_in(&self, cell: u16) -> Option<&InventoryItem> {
        self.items.iter().find(|item| item.cell == cell)
    }

    /// The top cell (of the inventory window) of the item that covers the cell at `address`.
    fn item_cell_at(&self, host: &InterfaceHost, address: CellAddress) -> Option<u16> {
        let (part, _) = self.inventory_cell_of(host, address)?;
        let item = host.desktop.view(self.handle)?.item_at((address.slots, address.cell))?;
        Some(part.first_cell + u16::try_from(item.cell).ok()?)
    }

    /// The parts that hold items right now: the open page of the bag and the slot of every worn item.
    fn item_parts(&self) -> impl Iterator<Item = ItemPart> {
        let bag = ItemPart { id: BAG_ID, first_cell: self.bag_page as u16 * BAG_PAGE_CELL_COUNT, cell_count: BAG_PAGE_CELL_COUNT };
        std::iter::once(bag).chain(WORN_SLOTS.into_iter().map(ItemPart::worn))
    }

    /// The part a cell of one of the screen's slot parts belongs to, and the cell of the inventory window it is.
    fn inventory_cell_of(&self, host: &InterfaceHost, address: CellAddress) -> Option<(ItemPart, u16)> {
        let view = host.desktop.view((address.screen == self.handle).then_some(self.handle)?)?;
        let id = view.id_of(address.slots)?;
        let part = self.item_parts().find(|part| part.id == id)?;
        let cell_in_part = u16::try_from(address.cell).ok().filter(|cell| *cell < part.cell_count)?;
        Some((part, part.first_cell + cell_in_part))
    }

    /// The cell of the inventory window that lies at `address`; `None` when that is no cell of this screen.
    /// Another screen asks this about an item that was carried from here onto it (the quick slot bar).
    pub fn cell_at(&self, host: &InterfaceHost, address: CellAddress) -> Option<u16> {
        self.inventory_cell_of(host, address).map(|(_, cell)| cell)
    }

    /// What an item put down on another cell means (`uiinventory.py` `SelectEmptySlot`, `SelectItemSlot`,
    /// `__DropSrcItemToDestItemInInventory`). Onto another item, an item that works on items is used on it.
    /// Otherwise: onto a worn slot the item is used (the server knows where it is worn), anywhere else it is
    /// moved; `count` of it when the user carried a part of the stack to an empty cell.
    fn request_of_move(&self, host: &InterfaceHost, from: CellAddress, to: CellAddress, count: Option<u32>) -> Option<InventoryRequest> {
        let ((from_part, from_cell), (to_part, to_cell)) = (self.inventory_cell_of(host, from)?, self.inventory_cell_of(host, to)?);
        let target = self.item_cell_at(host, to).filter(|target_cell| *target_cell != from_cell).and_then(|target_cell| self.item_in(target_cell));
        if let (Some(used), Some(target)) = (self.item_in(from_cell), target) {
            let use_on_target = InventoryAction::UseItemOnItem { from: from_cell, to: target.cell };
            let confirm = |question: ItemUseQuestionKind| InventoryRequest::ConfirmUseOnItem { from: from_cell, to: target.cell, question };
            match used.effect_on_items {
                // A scroll put down on its like joins that stack.
                EffectOnItems::Refines if used.vnum != target.vnum => return Some(InventoryRequest::Act(use_on_target)),
                EffectOnItems::Applies => return Some(InventoryRequest::Act(use_on_target)),
                EffectOnItems::SetsStone => return Some(confirm(ItemUseQuestionKind::SetStone)),
                EffectOnItems::RemovesStones => return Some(confirm(ItemUseQuestionKind::RemoveStones)),
                EffectOnItems::Refines | EffectOnItems::None => {}
            }
        }
        // Onto another item the whole stack goes, whatever part of it was carried.
        let moved_count = count.filter(|_| target.is_none()).and_then(|count| u16::try_from(count).ok()).unwrap_or(0);
        match (from_part.is_worn(), to_part.is_worn()) {
            // From one worn slot to another: nothing to do.
            (true, true) => None,
            (false, true) => Some(InventoryRequest::Act(InventoryAction::UseItem { cell: from_cell })),
            (_, false) => Some(InventoryRequest::Act(InventoryAction::MoveItem { from: from_cell, to: to_cell, count: moved_count })),
        }
    }

    /// What a click with the split key on an item means: a carried stack of more than one can be parted.
    fn request_of_split(&self, host: &InterfaceHost, address: CellAddress) -> Option<InventoryRequest> {
        let (part, _) = self.inventory_cell_of(host, address)?;
        let cell = self.item_cell_at(host, address)?;
        (!part.is_worn() && self.item_in(cell)?.count > 1).then_some(InventoryRequest::AskStackPart { address, cell })
    }

    /// Marks the `chosen`th of a group of buttons as selected and the others as not.
    fn mark_chosen(view: &mut ScreenView, button_ids: &[&str], chosen: usize) {
        for (index, id) in button_ids.iter().enumerate() {
            view.set_selected(id, index == chosen);
        }
    }

    /// What an item put down outside every screen means (`game.py` `__DropItem`).
    fn request_of_drop_outside(&self, host: &InterfaceHost, from: CellAddress, count: Option<u32>) -> Option<InventoryRequest> {
        let (part, cell) = self.inventory_cell_of(host, from)?;
        Some(if part.is_worn() { InventoryRequest::RefuseWornDrop } else { InventoryRequest::ConfirmDrop { cell, count: count.and_then(|count| u16::try_from(count).ok()) } })
    }

    /// Acts on something the user did; events of other screens are ignored. Returns what has to happen for it,
    /// if anything.
    pub fn handle_event(&mut self, host: &mut InterfaceHost, event: &InterfaceEvent) -> Option<InventoryRequest> {
        match event {
            InterfaceEvent::ButtonClicked { screen, button } if *screen == self.handle => {
                let id = host.desktop.view(self.handle).and_then(|view| view.id_of(*button)).map(str::to_owned)?;
                if let Some(page) = BAG_PAGE_BUTTON_IDS.iter().position(|button_id| *button_id == id) {
                    self.bag_page = page;
                } else if let Some(page) = EQUIPMENT_PAGE_BUTTON_IDS.iter().position(|button_id| *button_id == id) {
                    self.equipment_page = page;
                }
                self.refresh(host);
                None
            }
            InterfaceEvent::ItemUsed(address) => self.inventory_cell_of(host, *address).map(|(_, cell)| InventoryRequest::Act(InventoryAction::UseItem { cell })),
            InterfaceEvent::ItemMoved { from, to, count } => self.request_of_move(host, *from, *to, *count),
            InterfaceEvent::ItemDroppedOutside { from, count } => self.request_of_drop_outside(host, *from, *count),
            InterfaceEvent::ItemSplitRequested(address) => self.request_of_split(host, *address),
            _ => None,
        }
    }
}

impl ThemedScreen for InventoryScreen {
    fn refresh(&self, host: &mut InterfaceHost) {
        let Some(view) = host.desktop.view_mut(self.handle) else { return };
        Self::mark_chosen(view, &BAG_PAGE_BUTTON_IDS, self.bag_page);
        Self::mark_chosen(view, &EQUIPMENT_PAGE_BUTTON_IDS, self.equipment_page);
        for (index, id) in EQUIPMENT_PAGE_PANEL_IDS.iter().enumerate() {
            view.set_hidden(id, index != self.equipment_page);
        }
        view.set_hidden(NEVER_SHOWN_PANEL_ID, true);
        for id in REPLACED_MONEY_PART_IDS {
            view.set_hidden(id, true);
        }
        for part in self.item_parts() {
            let slot_items = self.items.iter().filter(|item| part.holds(item.cell)).map(|item| SlotItem {
                height_cells: item.height_cells,
                // A single item shows no number, like the old client.
                count_text: (item.count > 1).then(|| item.count.to_string()),
                tooltip: item.tooltip.clone(),
                is_marked: item.is_switched_on || self.new_item_cells.contains(&item.cell),
                ..SlotItem::new(usize::from(item.cell - part.first_cell), item.icon_path.clone())
            });
            view.set_slot_items(part.id, slot_items.collect());
        }
    }
}

#[cfg(test)]
#[path = "../../../../../../tests/unit/client/app/game/screens/inventory_screen.rs"]
mod tests;
