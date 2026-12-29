//! The window of one storage of the account: the safebox or the mall (`uisafebox.py` `SafeboxWindow`, `MallWindow`). Both
//! are the same screen of a theme, opened twice; the mall's root part has the class `mall`.
//!
//! | The user | What happens |
//! |---|---|
//! | carries an item of the character onto a cell | it is put into the safebox; the mall takes nothing |
//! | carries an item of the storage onto a cell of the character's windows | it is taken out |
//! | carries an item of the safebox to another cell | it is moved |
//! | closes the window | the server is told |
//!
//! The screen changes nothing by itself: what the user wants comes back as a [`StorageWish`]. The old client shows only the
//! first of the mall's pages; here it has the page buttons of the safebox.

use anyhow::Result;
use hyunasf_client::events::ItemPlace;
use hyunasf_client::storage::{StorageKind, StorageNotice, StorageRequest};
use hyunasf_ui::{CellAddress, InterfaceEvent, ScreenHandle, ScreenRole};

use super::ThemedScreen;
use super::inventory_screen::InventoryItem;
use super::item_cells::{ItemPart, ShownItems, mark_chosen};
use crate::game::storage::{PAGE_CELL_COUNT, PAGE_COUNT, Storage, StoredItem};
use crate::interface_host::InterfaceHost;
use crate::interface_theme::ScreenContract;

/// Name of the screen's theme files.
pub const SCREEN_NAME: &str = "storage";
/// The storage's cells, 5 columns and 9 rows: one page of it.
const ITEMS_ID: &str = "items";
/// The buttons that choose the page. Those of pages the storage does not have are hidden.
const PAGE_BUTTON_IDS: [&str; PAGE_COUNT] = ["page-1", "page-2", "page-3"];
/// Opens the window that changes the password. The mall does not have it, as in the old client.
const CHANGE_PASSWORD_BUTTON_ID: &str = "change-password-button";
/// The window itself, which gets the class `mall`; its heading; and a second button that closes it. A theme may leave them
/// out.
const ROOT_ID: &str = "storage-window";
const MALL_CLASS: &str = "mall";
const TITLE_ID: &str = "title";
const CLOSE_BUTTON_ID: &str = "close-button";

/// What has to happen for something the user did in the window.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StorageWish {
    Ask(StorageRequest),
    /// Something was put down on the mall: the player is told that it takes nothing.
    RefuseToStore,
    ChangePassword,
    /// The user closed the window: the server has to be told.
    Leave,
}

pub struct StorageScreen {
    handle: ScreenHandle,
    kind: StorageKind,
    /// `None` while the storage is closed.
    storage: Option<Storage>,
    page: usize,
    items: ShownItems,
}

impl StorageScreen {
    /// What a theme has to give this screen.
    pub fn contract() -> ScreenContract {
        ScreenContract { screen_name: SCREEN_NAME, required_ids: PAGE_BUTTON_IDS.into_iter().chain([ITEMS_ID, CHANGE_PASSWORD_BUTTON_ID]).collect() }
    }

    /// Reads the window of the storage `kind` from the theme in use; it starts hidden.
    pub fn open(host: &mut InterfaceHost, kind: StorageKind) -> Result<Self> {
        let contract = Self::contract();
        let handle = host.open_screen(contract.screen_name, &contract.required_ids, ScreenRole::Window)?;
        host.desktop.set_shown(handle, false);
        let screen = Self { handle, kind, storage: None, page: 0, items: ShownItems::default() };
        screen.refresh(host);
        Ok(screen)
    }

    pub fn storage(&self) -> Option<&Storage> {
        self.storage.as_ref()
    }

    /// Takes in what the server said about this storage. What the items look like follows with [`Self::set_items`].
    pub fn apply(&mut self, host: &mut InterfaceHost, notice: &StorageNotice) {
        match (notice, &mut self.storage) {
            (StorageNotice::Opened { rows, .. }, storage) => {
                *storage = Some(Storage::with_rows(*rows));
                self.page = 0;
                self.items = ShownItems::default();
                self.refresh(host);
                // A window that is already open comes to the front again only by being shown anew.
                host.desktop.set_shown(self.handle, false);
                host.desktop.set_shown(self.handle, true);
            }
            (StorageNotice::ItemPlaced { cell, vnum, properties, .. }, Some(storage)) => storage.place(StoredItem { cell: *cell, vnum: *vnum, properties: *properties }),
            (StorageNotice::ItemRemoved { cell, .. }, Some(storage)) => storage.remove(*cell),
            // Nothing is known of a storage that is closed; a password belongs to none in particular.
            (StorageNotice::ItemPlaced { .. } | StorageNotice::ItemRemoved { .. }, None) | (StorageNotice::WrongPassword, _) => {}
        }
    }

    /// Shows the items like this; each lies in the storage's cell its `cell` names.
    pub fn set_items(&mut self, host: &mut InterfaceHost, items: Vec<InventoryItem>) {
        if self.items.set(items) {
            self.refresh(host);
        }
    }

    /// The storage is closed: hides the window. The server is told nothing.
    pub fn withdraw(&mut self, host: &mut InterfaceHost) {
        (self.storage, self.page, self.items) = (None, 0, ShownItems::default());
        self.refresh(host);
        host.desktop.set_shown(self.handle, false);
    }

    /// The cells of all pages, open at the page that is shown. They are one part, so that a carried item is still known
    /// after the user turned the page.
    fn part(&self) -> ItemPart {
        ItemPart { id: ITEMS_ID, first_cell: 0, cell_count: self.storage.as_ref().map_or(0, Storage::cell_count), first_shown_cell: self.page as u16 * PAGE_CELL_COUNT }
    }

    /// The storage's cell at `address`; `None` when that is none of this window's.
    fn cell_at(&self, host: &InterfaceHost, address: CellAddress) -> Option<u8> {
        let view = host.desktop.view((address.screen == self.handle).then_some(self.handle)?)?;
        let is_cell = view.id_of(address.slots) == Some(ITEMS_ID) && address.cell < usize::from(self.part().cell_count);
        u8::try_from(address.cell).ok().filter(|_| is_cell)
    }

    /// What an item put down somewhere else means, when it comes from this storage or goes there.
    fn wish_of_move(&self, host: &InterfaceHost, from: CellAddress, to: CellAddress, place_at: impl Fn(&InterfaceHost, CellAddress) -> Option<ItemPlace>) -> Option<StorageWish> {
        let own_cell = self.cell_at(host, from).filter(|cell| self.storage.as_ref().is_some_and(|storage| storage.has_item(*cell)));
        match (own_cell, self.cell_at(host, to), self.kind) {
            (Some(from), Some(to), StorageKind::Safebox) => (from != to).then_some(StorageWish::Ask(StorageRequest::MoveWithin { from, to })),
            // Nothing is moved in the mall, and nobody expected it to be stored anew.
            (Some(_), Some(_), StorageKind::Mall) => None,
            (Some(cell), None, kind) => place_at(host, to).map(|place| StorageWish::Ask(StorageRequest::TakeOut { kind, cell, place })),
            (None, Some(cell), StorageKind::Safebox) => place_at(host, from).map(|place| StorageWish::Ask(StorageRequest::PutIn { place, cell })),
            (None, Some(_), StorageKind::Mall) => place_at(host, from).map(|_| StorageWish::RefuseToStore),
            (None, None, _) => None,
        }
    }

    /// Acts on something the user did. `place_at` says which place of the character's own windows lies at an address.
    /// Returns what has to happen for it, if anything.
    pub fn handle_event(&mut self, host: &mut InterfaceHost, event: &InterfaceEvent, place_at: impl Fn(&InterfaceHost, CellAddress) -> Option<ItemPlace>) -> Option<StorageWish> {
        match event {
            InterfaceEvent::ScreenHidden { screen } if *screen == self.handle => {
                self.withdraw(host);
                Some(StorageWish::Leave)
            }
            InterfaceEvent::ButtonClicked { screen, button } if *screen == self.handle => {
                let id = host.desktop.view(self.handle)?.id_of(*button)?;
                if id == CHANGE_PASSWORD_BUTTON_ID {
                    return Some(StorageWish::ChangePassword);
                }
                if id == CLOSE_BUTTON_ID {
                    self.withdraw(host);
                    return Some(StorageWish::Leave);
                }
                self.page = PAGE_BUTTON_IDS.iter().position(|button_id| *button_id == id)?;
                self.refresh(host);
                None
            }
            InterfaceEvent::ItemMoved { from, to, .. } => self.wish_of_move(host, *from, *to, place_at),
            _ => None,
        }
    }

    /// The window in words, for runs without one.
    pub fn summary(&self) -> String {
        let Some(storage) = &self.storage else { return "kapalı".to_owned() };
        let cells: Vec<String> = storage.items().iter().map(|item| format!("{} (hücre {}, {} adet)", item.vnum, item.cell, item.properties.count)).collect();
        format!("açık · sayfa {} / {} · {} eşya [{}]", self.page + 1, storage.page_count(), storage.items().len(), cells.join(", "))
    }
}

impl ThemedScreen for StorageScreen {
    fn refresh(&self, host: &mut InterfaceHost) {
        let title_key = match self.kind {
            StorageKind::Safebox => "SAFE_TITLE",
            StorageKind::Mall => "MALL_TITLE",
        };
        let title = host.texts().get(title_key).unwrap_or(title_key).to_owned();
        let Some(view) = host.desktop.view_mut(self.handle) else { return };
        let is_mall = self.kind == StorageKind::Mall;
        view.set_class(ROOT_ID, MALL_CLASS, is_mall);
        view.set_text(TITLE_ID, title);
        view.set_hidden(CHANGE_PASSWORD_BUTTON_ID, is_mall);
        mark_chosen(view, &PAGE_BUTTON_IDS, self.page);
        let page_count = self.storage.as_ref().map_or(1, Storage::page_count);
        for (page, id) in PAGE_BUTTON_IDS.iter().enumerate() {
            view.set_hidden(id, page >= page_count);
        }
        self.items.write_part_dimming(view, self.part(), |_| false);
    }
}

#[cfg(test)]
#[path = "../../../../../../tests/unit/client/app/game/screens/storage_screen.rs"]
mod tests;
