//! The special inventory: the carried cells behind the bag's pages, where books, stones, upgrade items, chests
//! bonus changers and costumes are kept apart from everything else.
//!
//! This is the old client's `CustomInventoryWindow` (`uiextendinventory.py`). The cells are sorted into
//! categories of four pages each; the window shows one page of one category at a time and remembers the page
//! each category was left at. The items are items of the inventory window like the bag's: what the user does with
//! them, and carrying them between this window and the bag, is the business of [`super::item_cells`].
//!
//! Two things are HyunaSF's own (the user's decisions of 2026-12-27): the costumes' category, whose cells lie behind the
//! worn ones (`hyunasf_protocol::carried_cells`), and the button that has the server move everything of the bag that
//! belongs here.
//!
//! Not here: the storeroom and the item shop storage, which the old client shows as two more categories of this
//! window; sorting and stacking; the mouse wheel turning the pages.

use std::collections::HashSet;

use anyhow::Result;
use hyunasf_protocol::carried_cells::{INVENTORY_COSTUME_END, INVENTORY_COSTUME_START, is_carried_cell};
use hyunasf_protocol::generated::constants::{INVENTORY_BOOK_START, INVENTORY_CHEST_START, INVENTORY_PAGE_SIZE, INVENTORY_SPECIAL_PAGE_COUNT, INVENTORY_STONE_START, INVENTORY_SWITCHER_START, INVENTORY_UPGRADE_START};
use hyunasf_ui::{CellAddress, InterfaceEvent, ScreenHandle, ScreenRole};

use super::ThemedScreen;
use super::item_cells::{InventoryItem, InventoryRequest, ItemPart, ItemWindow, ItemWindows, ShownItems, mark_chosen};
use crate::interface_host::InterfaceHost;
use crate::interface_theme::ScreenContract;

/// Name of the screen's theme files.
pub const SCREEN_NAME: &str = "special-inventory";
/// The part that holds the items of the open page.
const BAG_ID: &str = "bag";
/// The buttons that choose the page of the open category, first page first.
const PAGE_BUTTON_IDS: [&str; PAGE_COUNT] = ["page-1", "page-2", "page-3", "page-4"];
/// Has the server move everything of the bag that belongs here ([`COLLECT_COMMAND`]). A theme may leave it out.
const COLLECT_BUTTON_ID: &str = "collect-button";
/// The chat command the collect button stands for. Which items move, and where to, is the server's business.
pub const COLLECT_COMMAND: &str = "/collect_special_items";
/// Pages of a category, cells of a page, and the cells of the inventory window from the first one this window shows to
/// the one behind its last. The worn items' cells lie in between and are not this window's.
const PAGE_COUNT: usize = INVENTORY_SPECIAL_PAGE_COUNT as usize;
const PAGE_CELL_COUNT: u16 = INVENTORY_PAGE_SIZE as u16;
const FIRST_CELL: u16 = INVENTORY_BOOK_START as u16;
const END_CELL: u16 = INVENTORY_COSTUME_END as u16;

/// What a category of the special inventory keeps.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SpecialInventoryCategory {
    Books,
    Stones,
    UpgradeItems,
    Chests,
    Changers,
    Costumes,
}

impl SpecialInventoryCategory {
    /// In the order of their buttons, which is the order of their cells.
    pub const ALL: [Self; 6] = [Self::Books, Self::Stones, Self::UpgradeItems, Self::Chests, Self::Changers, Self::Costumes];

    /// The cell of the inventory window the category's first page starts at.
    fn first_cell(self) -> u16 {
        (match self {
            Self::Books => INVENTORY_BOOK_START,
            Self::Stones => INVENTORY_STONE_START,
            Self::UpgradeItems => INVENTORY_UPGRADE_START,
            Self::Chests => INVENTORY_CHEST_START,
            Self::Changers => INVENTORY_SWITCHER_START,
            Self::Costumes => INVENTORY_COSTUME_START,
        }) as u16
    }

    /// The id of the button that opens the category.
    fn button_id(self) -> &'static str {
        match self {
            Self::Books => "category-books",
            Self::Stones => "category-stones",
            Self::UpgradeItems => "category-upgrade-items",
            Self::Chests => "category-chests",
            Self::Changers => "category-changers",
            Self::Costumes => "category-costumes",
        }
    }

    /// Whether a theme has to have the category's button. The costumes came later: a theme without their button still
    /// shows the other categories.
    fn is_required(self) -> bool {
        self != Self::Costumes
    }

    fn index(self) -> usize {
        Self::ALL.iter().position(|category| *category == self).unwrap_or(0)
    }
}

pub struct SpecialInventoryScreen {
    handle: ScreenHandle,
    category: SpecialInventoryCategory,
    /// The page each category was left at.
    page_of_category: [usize; SpecialInventoryCategory::ALL.len()],
    items: ShownItems,
    /// The cells of the inventory window whose items lie on the table of a trade; they are dimmed.
    offered_cells: HashSet<u16>,
}

impl SpecialInventoryScreen {
    /// What a theme has to give this screen.
    pub fn contract() -> ScreenContract {
        ScreenContract { screen_name: SCREEN_NAME, required_ids: PAGE_BUTTON_IDS.into_iter().chain(SpecialInventoryCategory::ALL.into_iter().filter(|category| category.is_required()).map(SpecialInventoryCategory::button_id)).chain([BAG_ID]).collect() }
    }

    /// Reads the screen from the theme in use; it starts hidden, on the first page of the books.
    pub fn open(host: &mut InterfaceHost) -> Result<Self> {
        let contract = Self::contract();
        let handle = host.open_screen(contract.screen_name, &contract.required_ids, ScreenRole::Window)?;
        host.desktop.set_shown(handle, false);
        let screen = Self { handle, category: SpecialInventoryCategory::Books, page_of_category: [0; SpecialInventoryCategory::ALL.len()], items: ShownItems::default(), offered_cells: HashSet::new() };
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

    /// The open category and its open page, counted from 0.
    pub fn open_page(&self) -> (SpecialInventoryCategory, usize) {
        (self.category, self.page_of_category[self.category.index()])
    }

    /// Whether `cell` of the inventory window is one this window shows.
    fn shows_cell(cell: u16) -> bool {
        cell >= FIRST_CELL && is_carried_cell(cell)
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

    /// The pointer is on the item at `address` (or on none): an item the user has looked at is no longer new.
    pub fn pointer_is_on_item(&mut self, host: &mut InterfaceHost, address: Option<CellAddress>) {
        let hovered_cell = address.and_then(|address| ItemWindows::of([self as &dyn ItemWindow]).cell_at(host, address));
        if hovered_cell.is_some_and(|cell| self.items.look_at(cell)) {
            self.refresh(host);
        }
    }

    /// Acts on what the user did with the window itself: a category button opens that category at the page it
    /// was left at, a page button turns to that page of the open category. Events of other screens and what was
    /// done with items are left alone. Returns what has to happen for it, if anything.
    pub fn handle_own_event(&mut self, host: &mut InterfaceHost, event: &InterfaceEvent) -> Option<InventoryRequest> {
        let InterfaceEvent::ButtonClicked { screen, button } = event else { return None };
        let id = host.desktop.view((*screen == self.handle).then_some(self.handle)?).and_then(|view| view.id_of(*button)).map(str::to_owned)?;
        if id == COLLECT_BUTTON_ID {
            return Some(InventoryRequest::CollectSpecialItems);
        }
        if let Some(category) = SpecialInventoryCategory::ALL.into_iter().find(|category| category.button_id() == id) {
            self.category = category;
        } else {
            self.page_of_category[self.category.index()] = PAGE_BUTTON_IDS.iter().position(|button_id| *button_id == id)?;
        }
        self.refresh(host);
        None
    }
}

impl ItemWindow for SpecialInventoryScreen {
    fn handle(&self) -> ScreenHandle {
        self.handle
    }

    /// The cells of all categories, open at the open page of the open category. It is one part, so that a carried item is
    /// still known after another category was opened. The worn items' cells inside its range are never seen: no page
    /// starts there, and [`Self::shows_cell`] keeps their items out.
    fn item_parts(&self) -> Vec<ItemPart> {
        let (category, page) = self.open_page();
        vec![ItemPart { id: BAG_ID, first_cell: FIRST_CELL, cell_count: END_CELL - FIRST_CELL, first_shown_cell: category.first_cell() + page as u16 * PAGE_CELL_COUNT }]
    }

    fn shown_items(&self) -> &ShownItems {
        &self.items
    }
}

impl ThemedScreen for SpecialInventoryScreen {
    fn refresh(&self, host: &mut InterfaceHost) {
        let Some(view) = host.desktop.view_mut(self.handle) else { return };
        let (category, page) = self.open_page();
        mark_chosen(view, &SpecialInventoryCategory::ALL.map(SpecialInventoryCategory::button_id), category.index());
        mark_chosen(view, &PAGE_BUTTON_IDS, page);
        for part in self.item_parts() {
            self.items.write_part_dimming(view, part, |cell| self.offered_cells.contains(&cell));
        }
    }
}

#[cfg(test)]
#[path = "../../../../../../tests/unit/client/app/game/screens/special_inventory_screen.rs"]
mod tests;
