//! What the windows that show the character's items have in common: the inventory window
//! ([`super::inventory_screen`]) and the special inventory ([`super::special_inventory_screen`]).
//!
//! Both show cells of the same inventory window of the server (`INVENTORY`), each its own ones. A window names
//! the parts that hold items and the cell each part starts at ([`ItemPart`]); from that this module works out
//! what a cell of a screen is to the server and what the user's doings with items mean ([`ItemWindows`]),
//! whichever of the windows an item is carried from and to.
//!
//! The rules are the old client's (`uiinventory.py` and `uiextendinventory.py`: `SelectEmptySlot`,
//! `SelectItemSlot`, `__DropSrcItemToDestItemInInventory`; `game.py`: `__DropItem`).

use std::collections::HashSet;

use hyunasf_protocol::carried_cells::WORN_CELLS;
use hyunasf_ui::{CellAddress, InterfaceEvent, ScreenHandle, ScreenView, SlotItem, TooltipLine};

use super::inventory_screen::InventoryScreen;
use super::item_use_question::ItemUseQuestionKind;
use super::special_inventory_screen::SpecialInventoryScreen;
use crate::game::item_on_item::EffectOnItems;
use crate::interface_host::InterfaceHost;

/// The cell of the inventory window the worn items start at: the client numbers them behind the original carried cells
/// (`c_Equipment_Start`), which is how the server addresses them too. They end before the costume pages, whose cells
/// are carried ones again: ask [`is_worn_cell`], not whether a cell comes after this one.
pub(super) const FIRST_WORN_CELL: u16 = WORN_CELLS.start as u16;

/// Whether `cell` of the inventory window is one of something worn.
pub fn is_worn_cell(cell: u16) -> bool {
    WORN_CELLS.contains(&u32::from(cell))
}

/// An item of the inventory window as a window shows it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InventoryItem {
    /// The cell of the inventory window it lies in (its top cell); worn items have cells of their own.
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

/// What has to happen for something the user did with an item or in one of the item windows.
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
    /// The server is to move everything of the bag that has a special page of its own there.
    CollectSpecialItems,
    /// The server is to put the items of the bag in order.
    SortBag,
    /// The special inventory is to be shown when it is hidden and hidden when it is shown.
    ToggleSpecialInventory,
    /// The window of the dragon stones is to be shown when it is hidden and hidden when it is shown.
    ToggleDragonSoul,
    /// The mall, where bought items wait, is to be opened when it is closed and closed when it is open.
    ToggleMall,
    /// The wiki window is to be shown when it is hidden and hidden when it is shown.
    ToggleWiki,
    /// The wardrobe is to be shown when it is hidden and hidden when it is shown.
    ToggleWardrobe,
}

/// A part of a window that holds items, and the cell of the inventory window its first cell is.
///
/// A part with pages holds the cells of all of them and shows the open one (`first_shown_cell`): a cell is the
/// same cell of the part whatever page is open, so an item the user carries is still known after they turned
/// the page to put it down on another one.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct ItemPart {
    pub id: &'static str,
    pub first_cell: u16,
    pub cell_count: u16,
    /// The cell of the inventory window the part shows in its top left corner.
    pub first_shown_cell: u16,
}

impl ItemPart {
    /// The slot of the item worn at `wear_place` (`WEAR_*`).
    pub fn worn((wear_place, id): (u32, &'static str)) -> Self {
        let cell = FIRST_WORN_CELL + wear_place as u16;
        Self { id, first_cell: cell, cell_count: 1, first_shown_cell: cell }
    }

    fn is_worn(&self) -> bool {
        is_worn_cell(self.first_cell)
    }

    fn holds(&self, cell: u16) -> bool {
        (self.first_cell..self.first_cell + self.cell_count).contains(&cell)
    }
}

/// The items a window shows and which of them stand out as new to the character.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub(super) struct ShownItems {
    items: Vec<InventoryItem>,
    /// The cells whose items are new to the character and have not had the pointer on them yet.
    new_item_cells: HashSet<u16>,
}

impl ShownItems {
    /// Takes these items, and no others. Returns whether anything changed.
    pub fn set(&mut self, items: Vec<InventoryItem>) -> bool {
        if self.items == items {
            return false;
        }
        self.items = items;
        // An item that left its cell takes its newness along.
        self.new_item_cells.retain(|cell| self.items.iter().any(|item| item.cell == *cell));
        true
    }

    /// Makes the item in `cell` stand out as new (`HighlightSlot`). Returns whether anything changed.
    pub fn mark_new(&mut self, cell: u16) -> bool {
        self.new_item_cells.insert(cell)
    }

    /// The user has looked at the item in `cell`: it is no longer new (`OverInItem`). Returns whether anything
    /// changed.
    pub fn look_at(&mut self, cell: u16) -> bool {
        self.new_item_cells.remove(&cell)
    }

    fn item_in(&self, cell: u16) -> Option<&InventoryItem> {
        self.items.iter().find(|item| item.cell == cell)
    }

    /// Writes the items that lie in `part` into it, and which of its cells it shows. The items of the cells
    /// `is_held_back` names are shown as held back (dimmed).
    pub fn write_part_dimming(&self, view: &mut ScreenView, part: ItemPart, is_held_back: impl Fn(u16) -> bool) {
        view.set_first_shown_cell(part.id, usize::from(part.first_shown_cell - part.first_cell));
        let slot_items = self.items.iter().filter(|item| part.holds(item.cell)).map(|item| SlotItem {
            height_cells: item.height_cells,
            // A single item shows no number, like the old client.
            count_text: (item.count > 1).then(|| item.count.to_string()),
            tooltip: item.tooltip.clone(),
            is_marked: item.is_switched_on || self.new_item_cells.contains(&item.cell),
            is_dimmed: is_held_back(item.cell),
            ..SlotItem::new(usize::from(item.cell - part.first_cell), item.icon_path.clone())
        });
        view.set_slot_items(part.id, slot_items.collect());
    }
}

/// A window that shows items of the inventory window.
pub(super) trait ItemWindow {
    fn handle(&self) -> ScreenHandle;

    /// The parts that hold items right now (the open page, the slot of every worn item).
    fn item_parts(&self) -> Vec<ItemPart>;

    fn shown_items(&self) -> &ShownItems;
}

/// The item windows together: what a cell of any of them is, and what the user's doings with items mean.
pub struct ItemWindows<'windows> {
    windows: Vec<&'windows dyn ItemWindow>,
}

impl<'windows> ItemWindows<'windows> {
    pub(super) fn of(windows: impl IntoIterator<Item = &'windows dyn ItemWindow>) -> Self {
        Self { windows: windows.into_iter().collect() }
    }

    /// The inventory window and the special inventory, each as far as it is there.
    pub fn of_screens(inventory: Option<&'windows InventoryScreen>, special_inventory: Option<&'windows SpecialInventoryScreen>) -> Self {
        Self::of(inventory.map(|screen| screen as &dyn ItemWindow).into_iter().chain(special_inventory.map(|screen| screen as &dyn ItemWindow)))
    }

    fn item_in(&self, cell: u16) -> Option<&'windows InventoryItem> {
        self.windows.iter().find_map(|window| window.shown_items().item_in(cell))
    }

    /// The part a cell of one of the windows' slot parts belongs to, and the cell of the inventory window it is.
    fn part_and_cell_at(&self, host: &InterfaceHost, address: CellAddress) -> Option<(ItemPart, u16)> {
        let window = self.windows.iter().find(|window| window.handle() == address.screen)?;
        let id = host.desktop.view(window.handle())?.id_of(address.slots)?;
        let part = window.item_parts().into_iter().find(|part| part.id == id)?;
        let cell_in_part = u16::try_from(address.cell).ok().filter(|cell| *cell < part.cell_count)?;
        Some((part, part.first_cell + cell_in_part))
    }

    /// The cell of the inventory window that lies at `address`; `None` when that is no cell of these windows.
    pub fn cell_at(&self, host: &InterfaceHost, address: CellAddress) -> Option<u16> {
        self.part_and_cell_at(host, address).map(|(_, cell)| cell)
    }

    /// The top cell (of the inventory window) of the item that covers the cell at `address`.
    fn item_cell_at(&self, host: &InterfaceHost, address: CellAddress) -> Option<u16> {
        let (part, _) = self.part_and_cell_at(host, address)?;
        let item = host.desktop.view(address.screen)?.item_at((address.slots, address.cell))?;
        Some(part.first_cell + u16::try_from(item.cell).ok()?)
    }

    /// What an item put down on another cell means. Onto another item, an item that works on items is used on
    /// it. Otherwise: onto a worn slot the item is used (the server knows where it is worn), anywhere else it is
    /// moved; `count` of it when the user carried a part of the stack to an empty cell.
    fn request_of_move(&self, host: &InterfaceHost, from: CellAddress, to: CellAddress, count: Option<u32>) -> Option<InventoryRequest> {
        let ((from_part, from_cell), (to_part, to_cell)) = (self.part_and_cell_at(host, from)?, self.part_and_cell_at(host, to)?);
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
        let (part, _) = self.part_and_cell_at(host, address)?;
        let cell = self.item_cell_at(host, address)?;
        (!part.is_worn() && self.item_in(cell)?.count > 1).then_some(InventoryRequest::AskStackPart { address, cell })
    }

    /// What an item put down outside every screen means.
    fn request_of_drop_outside(&self, host: &InterfaceHost, from: CellAddress, count: Option<u32>) -> Option<InventoryRequest> {
        let (part, cell) = self.part_and_cell_at(host, from)?;
        Some(if part.is_worn() { InventoryRequest::RefuseWornDrop } else { InventoryRequest::ConfirmDrop { cell, count: count.and_then(|count| u16::try_from(count).ok()) } })
    }

    /// What has to happen for something the user did with an item of these windows; `None` for everything else.
    pub fn request_of(&self, host: &InterfaceHost, event: &InterfaceEvent) -> Option<InventoryRequest> {
        match event {
            InterfaceEvent::ItemUsed(address) => self.cell_at(host, *address).map(|cell| InventoryRequest::Act(InventoryAction::UseItem { cell })),
            InterfaceEvent::ItemMoved { from, to, count } => self.request_of_move(host, *from, *to, *count),
            InterfaceEvent::ItemDroppedOutside { from, count } => self.request_of_drop_outside(host, *from, *count),
            InterfaceEvent::ItemSplitRequested(address) => self.request_of_split(host, *address),
            _ => None,
        }
    }
}

/// Marks the `chosen`th of a group of buttons as selected and the others as not.
pub(super) fn mark_chosen(view: &mut ScreenView, button_ids: &[&str], chosen: usize) {
    for (index, id) in button_ids.iter().enumerate() {
        view.set_selected(id, index == chosen);
    }
}
