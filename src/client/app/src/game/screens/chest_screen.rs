//! The chest window (`uichestdrop.py` `ChestDropWindow`): what a chest of the bag can give, and how many of the stack are to be
//! opened at once.
//!
//! It opens with a look into a chest (Control and a click of the secondary button on it); a plain secondary click goes on
//! opening a single chest. The old client opens the window with every use of a chest; here a
//! single one is still opened at once, as before this window came.
//!
//! The screen changes nothing by itself: the number to open comes back as a [`ChestOrder`], and what was in the chests
//! arrives like any other item. The state is a [`ChestLook`].

use anyhow::Result;
use hyunasf_client::chest::ChestContents;
use hyunasf_ui::{InterfaceEvent, ScreenHandle, ScreenRole, SlotItem};

use super::ThemedScreen;
use super::inventory_screen::InventoryItem;
use crate::game::chest::{ChestLook, first_cell_of_page};
use crate::interface_host::InterfaceHost;
use crate::interface_theme::ScreenContract;

/// Name of the screen's theme files, and the id of its outermost part.
pub const SCREEN_NAME: &str = "chest";
/// What the chest can give: one page, 15 columns and 5 rows.
const CONTENTS_ID: &str = "contents";
/// Chooses how many are opened, the button that opens them and the text on it that says how many.
const AMOUNT_SLIDER_ID: &str = "amount-slider";
const OPEN_BUTTON_ID: &str = "open-button";
const OPEN_LABEL_ID: &str = "open-label";
/// Turn the pages; not shown while there is only one.
const PREVIOUS_PAGE_BUTTON_ID: &str = "previous-page-button";
const NEXT_PAGE_BUTTON_ID: &str = "next-page-button";
/// The number of the open page and the part around it, not shown while there is only one. A theme may leave them out.
const PAGE_NUMBER_ID: &str = "page-number";
const PAGE_NUMBER_BOX_ID: &str = "page-number-box";
/// The chest itself with the size of its stack. A theme may leave it out.
const CHEST_ITEM_ID: &str = "chest-item";
/// The class the outermost part has while there are several pages (the old client's button looks different then).
const SEVERAL_PAGES_CLASS: &str = "several-pages";

/// The chests the user wants opened: `count` of the kind in this cell of the inventory window.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ChestOrder {
    pub cell: u16,
    pub count: u16,
}

/// The items of the window as it shows them.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct ShownChest {
    pub chest: Option<InventoryItem>,
    /// Each in the cell it has when the pages are counted through.
    pub contents: Vec<InventoryItem>,
}

pub struct ChestScreen {
    handle: ScreenHandle,
    /// The chest that is looked into; `None` while the window is closed.
    look: Option<ChestLook>,
    shown: ShownChest,
}

impl ChestScreen {
    /// What a theme has to give this screen.
    pub fn contract() -> ScreenContract {
        ScreenContract { screen_name: SCREEN_NAME, required_ids: vec![CONTENTS_ID, AMOUNT_SLIDER_ID, OPEN_BUTTON_ID, OPEN_LABEL_ID, PREVIOUS_PAGE_BUTTON_ID, NEXT_PAGE_BUTTON_ID] }
    }

    /// Reads the screen from the theme in use; it starts hidden.
    pub fn open(host: &mut InterfaceHost) -> Result<Self> {
        let contract = Self::contract();
        let handle = host.open_screen(contract.screen_name, &contract.required_ids, ScreenRole::Window)?;
        host.desktop.set_shown(handle, false);
        Ok(Self { handle, look: None, shown: ShownChest::default() })
    }

    pub fn handle(&self) -> ScreenHandle {
        self.handle
    }

    /// The chest that is looked into.
    pub fn look(&self) -> Option<&ChestLook> {
        self.look.as_ref()
    }

    /// Shows the window for this chest, in front of the others. What is in it follows with [`Self::take_contents`].
    pub fn look_into(&mut self, host: &mut InterfaceHost, look: ChestLook) {
        (self.look, self.shown) = (Some(look), ShownChest::default());
        self.refresh(host);
        // A window that is already open comes to the front again only by being shown anew.
        host.desktop.set_shown(self.handle, false);
        host.desktop.set_shown(self.handle, true);
    }

    /// The server said what is in a chest. Returns whether that was the one looked into and nobody knows what is in it: the
    /// window is closed then.
    pub fn take_contents(&mut self, host: &mut InterfaceHost, contents: &ChestContents) -> bool {
        let Some(look) = &mut self.look else { return false };
        if !look.take_contents(contents) {
            return false;
        }
        let is_empty = look.is_known_to_be_empty();
        if is_empty {
            self.withdraw(host);
        } else {
            self.refresh(host);
        }
        is_empty
    }

    /// Shows the chest and its contents like this.
    pub fn set_items(&mut self, host: &mut InterfaceHost, shown: ShownChest) {
        if self.shown != shown {
            self.shown = shown;
            self.refresh(host);
        }
    }

    /// Says what lies in the chest's cell now, its number and how many: another item there, or none, closes the window.
    pub fn cell_holds(&mut self, host: &mut InterfaceHost, item: Option<(u32, u16)>) {
        let Some(look) = &mut self.look else { return };
        match item {
            Some((vnum, stack)) if vnum == look.vnum => {
                if look.stack != stack {
                    look.stack = stack;
                    self.refresh(host);
                }
            }
            _ => self.withdraw(host),
        }
    }

    /// Closes the window.
    pub fn withdraw(&mut self, host: &mut InterfaceHost) {
        (self.look, self.shown) = (None, ShownChest::default());
        self.refresh(host);
        host.desktop.set_shown(self.handle, false);
    }

    /// Acts on something the user did; events of other screens are ignored. Returns the chests to open, if any: the window
    /// is closed then, as in the old client.
    pub fn handle_event(&mut self, host: &mut InterfaceHost, event: &InterfaceEvent) -> Option<ChestOrder> {
        if event.screen() != self.handle {
            return None;
        }
        let look = self.look.as_mut()?;
        match event {
            InterfaceEvent::ScreenHidden { .. } => self.withdraw(host),
            InterfaceEvent::SliderMoved { share, .. } => {
                look.set_share(*share);
                self.refresh(host);
            }
            InterfaceEvent::ButtonClicked { button, .. } => {
                match host.desktop.view(self.handle)?.id_of(*button)? {
                    OPEN_BUTTON_ID => {
                        let order = ChestOrder { cell: look.cell, count: look.amount() };
                        self.withdraw(host);
                        return Some(order);
                    }
                    PREVIOUS_PAGE_BUTTON_ID => look.turn_page(false),
                    NEXT_PAGE_BUTTON_ID => look.turn_page(true),
                    _ => return None,
                }
                self.refresh(host);
            }
            _ => {}
        }
        None
    }

    /// The window in words, for runs without one.
    pub fn summary(&self) -> String {
        let Some(look) = &self.look else { return "kapalı".to_owned() };
        format!("açık · {} (hücre {}, {} adet) · {} kalem ({} gösteriliyor) · sayfa {}/{} · {} adet açılacak", look.vnum, look.cell, look.stack, look.items().len(), self.shown.contents.len(), look.page() + 1, look.page_count(), look.amount())
    }
}

/// `item` in the cell `cell` of a slot part. A single item shows no number, like the old client.
fn slot_item(item: &InventoryItem, cell: u16) -> SlotItem {
    SlotItem { height_cells: item.height_cells, count_text: (item.count > 1).then(|| item.count.to_string()), tooltip: item.tooltip.clone(), ..SlotItem::new(usize::from(cell), item.icon_path.clone()) }
}

impl ThemedScreen for ChestScreen {
    fn refresh(&self, host: &mut InterfaceHost) {
        let Some(view) = host.desktop.view_mut(self.handle) else { return };
        view.set_slot_items(CONTENTS_ID, self.shown.contents.iter().map(|item| slot_item(item, item.cell)).collect());
        view.set_slot_items(CHEST_ITEM_ID, self.shown.chest.iter().map(|chest| slot_item(chest, 0)).collect());
        let Some(look) = &self.look else { return };
        view.set_first_shown_cell(CONTENTS_ID, usize::from(first_cell_of_page(look.page())));
        view.set_slider_share(AMOUNT_SLIDER_ID, look.share());
        view.set_text(OPEN_LABEL_ID, format!("{} adet aç", look.amount()));
        view.set_text(PAGE_NUMBER_ID, (look.page() + 1).to_string());
        let has_several_pages = look.page_count() > 1;
        for id in [PREVIOUS_PAGE_BUTTON_ID, NEXT_PAGE_BUTTON_ID, PAGE_NUMBER_BOX_ID] {
            view.set_hidden(id, !has_several_pages);
        }
        view.set_class(SCREEN_NAME, SEVERAL_PAGES_CLASS, has_several_pages);
    }
}

#[cfg(test)]
#[path = "../../../../../../tests/unit/client/app/game/screens/chest_screen.rs"]
mod tests;
