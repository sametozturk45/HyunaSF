//! The window of a shopkeeper (`uishop.py` `ShopDialog`): what it sells, and the two buttons that turn a click into
//! buying or selling.
//!
//! | The user | What happens |
//! |---|---|
//! | clicks an item of the shop with the secondary button | it is bought at once |
//! | carries an item of the shop into the bag, or clicks it in the buying mode | asked first ([`super::shop_question`]) |
//! | carries an item of the bag onto the shop's cells, or clicks it in the selling mode | asked first |
//! | closes the window, or walks away | the server is told: until then it opens no other shop |
//!
//! The screen changes nothing by itself: what the user wants comes back as a [`ShopRequest`]. The buttons do what the
//! old client's cursors do; the pointer keeps its look here, the button that is down shows the mode.
//!
//! Not here: shops with tabs and other coins, and the shops of players, which this server does not have.

use anyhow::Result;
use hyunasf_client::shop::ShopOffer;
use hyunasf_ui::{CarriedItem, CellAddress, InterfaceEvent, ScreenHandle, ScreenRole, SlotItem};

use super::ThemedScreen;
use super::inventory_screen::InventoryItem;
use crate::game::shop::TradeMode;
use crate::interface_host::InterfaceHost;
use crate::interface_theme::ScreenContract;

/// Name of the screen's theme files.
pub const SCREEN_NAME: &str = "shop";
/// The shop's cells, 5 columns and 8 rows (`SHOP_SLOT_COUNT`).
const ITEMS_ID: &str = "items";
/// The buttons of the two modes; the one of the mode that is on is `:selected`.
const BUY_BUTTON_ID: &str = "buy-button";
const SELL_BUTTON_ID: &str = "sell-button";

/// What has to happen for something the user did in the shop.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ShopRequest {
    /// Buy what lies in this cell of the shop.
    Buy { cell: u8 },
    /// Ask the user whether to buy what lies in this cell of the shop.
    AskToBuy { cell: u8 },
    /// Ask the user whether to sell the item in this cell of the inventory window: `count` of it when the user carried
    /// only a part of the stack.
    AskToSell { cell: u16, count: Option<u16> },
    /// The chat tells the player what the mode that is on is for.
    Hint(TradeMode),
    /// The user closed the window: the server has to be told.
    Leave,
}

pub struct ShopScreen {
    handle: ScreenHandle,
    /// What the shop sells; empty while no shop is open.
    offers: Vec<ShopOffer>,
    /// The same as the window shows it.
    items: Vec<InventoryItem>,
    mode: Option<TradeMode>,
}

impl ShopScreen {
    /// What a theme has to give this screen.
    pub fn contract() -> ScreenContract {
        ScreenContract { screen_name: SCREEN_NAME, required_ids: vec![ITEMS_ID, BUY_BUTTON_ID, SELL_BUTTON_ID] }
    }

    /// Reads the screen from the theme in use; it starts hidden.
    pub fn open(host: &mut InterfaceHost) -> Result<Self> {
        let contract = Self::contract();
        let handle = host.open_screen(contract.screen_name, &contract.required_ids, ScreenRole::Window)?;
        host.desktop.set_shown(handle, false);
        Ok(Self { handle, offers: Vec::new(), items: Vec::new(), mode: None })
    }

    pub fn is_shown(&self, host: &InterfaceHost) -> bool {
        host.desktop.is_shown(self.handle)
    }

    pub fn offers(&self) -> &[ShopOffer] {
        &self.offers
    }

    /// What the shop sells in its cell `cell`.
    pub fn offer(&self, cell: u8) -> Option<&ShopOffer> {
        self.offers.iter().find(|offer| offer.cell == cell)
    }

    pub fn mode(&self) -> Option<TradeMode> {
        self.mode
    }

    /// A shop opened with these goods: shows the window in front of the others. What the goods look like follows with
    /// [`Self::set_items`].
    pub fn visit(&mut self, host: &mut InterfaceHost, offers: Vec<ShopOffer>) {
        (self.offers, self.items, self.mode) = (offers, Vec::new(), None);
        self.refresh(host);
        // A window that is already open comes to the front again only by being shown anew.
        host.desktop.set_shown(self.handle, false);
        host.desktop.set_shown(self.handle, true);
    }

    /// Shows the goods like this; each lies in the shop's cell its `cell` names.
    pub fn set_items(&mut self, host: &mut InterfaceHost, items: Vec<InventoryItem>) {
        if self.items != items {
            self.items = items;
            self.refresh(host);
        }
    }

    /// The visit is over: hides the window. The server is told nothing.
    pub fn withdraw(&mut self, host: &mut InterfaceHost) {
        (self.offers, self.items, self.mode) = (Vec::new(), Vec::new(), None);
        self.refresh(host);
        host.desktop.set_shown(self.handle, false);
    }

    /// The shop's cell with something in it whose top is at `address`.
    fn offered_cell_at(&self, address: CellAddress) -> Option<u8> {
        u8::try_from(address.cell).ok().filter(|cell| address.screen == self.handle && self.offer(*cell).is_some())
    }

    /// Acts on something the user did. `inventory_cell_at` says which cell of the inventory window lies at an address of
    /// the windows that show it. Returns what has to happen for it, if anything; the event is nobody else's then.
    pub fn handle_event(&mut self, host: &mut InterfaceHost, event: &InterfaceEvent, inventory_cell_at: impl Fn(&InterfaceHost, CellAddress) -> Option<u16>) -> Option<ShopRequest> {
        match event {
            InterfaceEvent::ScreenHidden { screen } if *screen == self.handle => {
                self.withdraw(host);
                Some(ShopRequest::Leave)
            }
            InterfaceEvent::ButtonClicked { screen, button } if *screen == self.handle => {
                let mode = match host.desktop.view(self.handle)?.id_of(*button)? {
                    BUY_BUTTON_ID => TradeMode::Buy,
                    SELL_BUTTON_ID => TradeMode::Sell,
                    _ => return None,
                };
                // A click on the button that is down lets it up again.
                self.mode = (self.mode != Some(mode)).then_some(mode);
                self.refresh(host);
                self.mode.map(ShopRequest::Hint)
            }
            InterfaceEvent::ItemUsed(address) => self.offered_cell_at(*address).map(|cell| ShopRequest::Buy { cell }),
            InterfaceEvent::ItemMoved { from, to, count } => {
                if let Some(cell) = self.offered_cell_at(*from) {
                    return inventory_cell_at(host, *to).map(|_| ShopRequest::AskToBuy { cell });
                }
                let count = count.and_then(|count| u16::try_from(count).ok());
                inventory_cell_at(host, *from).filter(|_| to.screen == self.handle).map(|cell| ShopRequest::AskToSell { cell, count })
            }
            _ => None,
        }
    }

    /// What picking `carried` up means in the mode that is on; `None` when it only means carrying it. `inventory_cell`
    /// is the cell of the inventory window it comes from, if it comes from there.
    pub fn request_of_picked(&self, carried: &CarriedItem, inventory_cell: Option<u16>) -> Option<ShopRequest> {
        let mode = self.mode?;
        match (mode, self.offered_cell_at(carried.from), inventory_cell) {
            (TradeMode::Buy, Some(cell), _) => Some(ShopRequest::AskToBuy { cell }),
            (TradeMode::Sell, None, Some(cell)) => Some(ShopRequest::AskToSell { cell, count: carried.count.and_then(|count| u16::try_from(count).ok()) }),
            (_, None, None) => None,
            _ => Some(ShopRequest::Hint(mode)),
        }
    }

    /// The window in words, for runs without one.
    pub fn summary(&self, host: &InterfaceHost) -> String {
        if !self.is_shown(host) {
            return "kapalı".to_owned();
        }
        let mode = match self.mode {
            Some(TradeMode::Buy) => " · alma kipi",
            Some(TradeMode::Sell) => " · satma kipi",
            None => "",
        };
        format!("açık · {} kalem ({} gösteriliyor){mode}", self.offers.len(), self.items.len())
    }
}

impl ThemedScreen for ShopScreen {
    fn refresh(&self, host: &mut InterfaceHost) {
        let Some(view) = host.desktop.view_mut(self.handle) else { return };
        let slot_items = self.items.iter().map(|item| SlotItem {
            height_cells: item.height_cells,
            // A single item shows no number, like the old client.
            count_text: (item.count > 1).then(|| item.count.to_string()),
            tooltip: item.tooltip.clone(),
            ..SlotItem::new(usize::from(item.cell), item.icon_path.clone())
        });
        view.set_slot_items(ITEMS_ID, slot_items.collect());
        view.set_selected(BUY_BUTTON_ID, self.mode == Some(TradeMode::Buy));
        view.set_selected(SELL_BUTTON_ID, self.mode == Some(TradeMode::Sell));
    }
}

#[cfg(test)]
#[path = "../../../../../../tests/unit/client/app/game/screens/shop_screen.rs"]
mod tests;
