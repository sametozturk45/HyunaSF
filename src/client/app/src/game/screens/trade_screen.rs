//! The window of a trade between two players (`uiexchange.py` `ExchangeDialog`): what each of them offers and who has
//! accepted.
//!
//! | The user | What happens |
//! |---|---|
//! | carries an item of the bag (or a dragon stone) onto the own cells | it is laid on the table |
//! | clicks an own item on the table, with either button | it is taken back |
//! | clicks one of the own amounts | asked how much ([`super::trade_money_question`]) |
//! | clicks the accept button | the deal is accepted as it lies there |
//! | closes the window | the trade is over for both |
//!
//! The screen changes nothing by itself: what the user wants comes back as a [`TradeAction`], and what lies on the table
//! comes from the server ([`crate::game::trade::Trade`]).
//!
//! Unlike the old client's window an item can be taken back (the server knows how, the old client has no way to ask for
//! it), and each currency is asked for on its own.

use anyhow::Result;
use hyunasf_client::events::ItemPlace;
use hyunasf_client::trade::Currency;
use hyunasf_ui::{CellAddress, InterfaceEvent, ScreenHandle, ScreenRole, ScreenView, SlotItem};

use super::ThemedScreen;
use super::inventory_screen::InventoryItem;
use super::money_screen::grouped_amount;
use crate::game::trade::{Offer, Trade};
use crate::interface_host::InterfaceHost;
use crate::interface_theme::ScreenContract;

/// Name of the screen's theme files.
pub const SCREEN_NAME: &str = "trade";
/// The heading, which names the other player. A theme may leave it out.
const TITLE_ID: &str = "title";
const ACCEPT_BUTTON_ID: &str = "accept-button";

/// The parts that show what one of the two offers. Both have to see all of the other's offer, so a theme can leave none
/// of them out.
struct SideParts {
    /// 4 columns and 3 rows.
    items: &'static str,
    /// The texts with the amounts.
    money: [(Currency, &'static str); 3],
    /// `:selected` while the side accepts.
    accept_light: &'static str,
}

const OWN_PARTS: SideParts = SideParts { items: "own-items", money: [(Currency::Gold, "own-gold"), (Currency::Cheque, "own-cheque"), (Currency::Gem, "own-gem")], accept_light: "own-accept-light" };
const PARTNER_PARTS: SideParts = SideParts { items: "partner-items", money: [(Currency::Gold, "partner-gold"), (Currency::Cheque, "partner-cheque"), (Currency::Gem, "partner-gem")], accept_light: "partner-accept-light" };
/// The buttons that ask how much is to be laid down.
const MONEY_BUTTON_IDS: [(&str, Currency); 3] = [("own-gold-button", Currency::Gold), ("own-cheque-button", Currency::Cheque), ("own-gem-button", Currency::Gem)];

/// What the user wants of the trade.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TradeAction {
    /// Lay the item at `place` on the table, its top in `cell`. `is_part_of_stack` when only a part of it was carried.
    LayItem { place: ItemPlace, cell: u8, is_part_of_stack: bool },
    /// Take back the own item that covers this cell.
    TakeItemBack { cell: u8 },
    /// Ask how much of this is to be laid down.
    AskForMoney(Currency),
    Accept,
    /// The user closed the window: the server has to be told.
    Leave,
}

pub struct TradeScreen {
    handle: ScreenHandle,
    /// Who the other one is, as the heading says it.
    title: String,
    /// `None` hides the window.
    trade: Option<Trade>,
    /// What lies on the two sides as the window shows it.
    own_items: Vec<InventoryItem>,
    partner_items: Vec<InventoryItem>,
}

impl TradeScreen {
    /// What a theme has to give this screen.
    pub fn contract() -> ScreenContract {
        let of_side = |parts: SideParts| [parts.items, parts.accept_light].into_iter().chain(parts.money.map(|(_, id)| id));
        ScreenContract { screen_name: SCREEN_NAME, required_ids: of_side(OWN_PARTS).chain(of_side(PARTNER_PARTS)).chain(MONEY_BUTTON_IDS.map(|(id, _)| id)).chain([ACCEPT_BUTTON_ID]).collect() }
    }

    /// Reads the screen from the theme in use; it starts hidden.
    pub fn open(host: &mut InterfaceHost) -> Result<Self> {
        let contract = Self::contract();
        let handle = host.open_screen(contract.screen_name, &contract.required_ids, ScreenRole::Window)?;
        host.desktop.set_shown(handle, false);
        Ok(Self { handle, title: String::new(), trade: None, own_items: Vec::new(), partner_items: Vec::new() })
    }

    pub fn is_shown(&self, host: &InterfaceHost) -> bool {
        host.desktop.is_shown(self.handle)
    }

    /// The open trade.
    pub fn trade(&self) -> Option<&Trade> {
        self.trade.as_ref()
    }

    /// A trade opened: shows an empty table in front of the other windows.
    pub fn begin(&mut self, host: &mut InterfaceHost, trade: Trade, title: String) {
        self.withdraw(host);
        (self.trade, self.title) = (Some(trade), title);
        self.refresh(host);
        host.desktop.set_shown(self.handle, true);
    }

    /// Changes the open trade as `change` says and shows it. The items' looks follow with [`Self::set_items`].
    pub fn change(&mut self, host: &mut InterfaceHost, change: impl FnOnce(&mut Trade)) {
        if let Some(trade) = &mut self.trade {
            change(trade);
            self.refresh(host);
        }
    }

    /// Shows the items on the table like this; each lies in the table's cell its `cell` names.
    pub fn set_items(&mut self, host: &mut InterfaceHost, own_items: Vec<InventoryItem>, partner_items: Vec<InventoryItem>) {
        if self.own_items != own_items || self.partner_items != partner_items {
            (self.own_items, self.partner_items) = (own_items, partner_items);
            self.refresh(host);
        }
    }

    /// The trade is over: hides the window. The server is told nothing.
    pub fn withdraw(&mut self, host: &mut InterfaceHost) {
        (self.trade, self.own_items, self.partner_items) = (None, Vec::new(), Vec::new());
        self.title.clear();
        self.refresh(host);
        host.desktop.set_shown(self.handle, false);
    }

    /// The cell of the part `id` that lies at `address`.
    fn cell_of_part(&self, host: &InterfaceHost, address: CellAddress, id: &str) -> Option<u8> {
        let view = host.desktop.view((address.screen == self.handle).then_some(self.handle)?)?;
        u8::try_from(address.cell).ok().filter(|_| view.id_of(address.slots) == Some(id))
    }

    /// Acts on something the user did. `place_at` says which of the character's items lies at an address of the windows
    /// that show them. Returns what has to happen for it, if anything; the event is nobody else's then.
    pub fn handle_event(&mut self, host: &mut InterfaceHost, event: &InterfaceEvent, place_at: impl Fn(&InterfaceHost, CellAddress) -> Option<ItemPlace>) -> Option<TradeAction> {
        self.trade.as_ref()?;
        match event {
            InterfaceEvent::ScreenHidden { screen } if *screen == self.handle => {
                self.withdraw(host);
                Some(TradeAction::Leave)
            }
            InterfaceEvent::ButtonClicked { screen, button } if *screen == self.handle => match host.desktop.view(self.handle)?.id_of(*button)? {
                ACCEPT_BUTTON_ID => Some(TradeAction::Accept),
                id => MONEY_BUTTON_IDS.iter().find(|(button_id, _)| *button_id == id).map(|(_, currency)| TradeAction::AskForMoney(*currency)),
            },
            InterfaceEvent::ItemUsed(address) => self.cell_of_part(host, *address, OWN_PARTS.items).map(|cell| TradeAction::TakeItemBack { cell }),
            // Wherever an own item is carried from the table, it goes back to the bag.
            InterfaceEvent::ItemMoved { from, .. } | InterfaceEvent::ItemDroppedOutside { from, .. } if from.screen == self.handle => self.cell_of_part(host, *from, OWN_PARTS.items).map(|cell| TradeAction::TakeItemBack { cell }),
            InterfaceEvent::ItemMoved { from, to, count } => {
                let cell = self.cell_of_part(host, *to, OWN_PARTS.items)?;
                place_at(host, *from).map(|place| TradeAction::LayItem { place, cell, is_part_of_stack: count.is_some() })
            }
            _ => None,
        }
    }

    /// Whether what the user picked up at `from` lies on this window's table: it is not carried then. An own item is
    /// taken back instead ([`TradeAction`]); the other one's stays where it is.
    pub fn picked_from_table(&self, host: &InterfaceHost, from: CellAddress) -> Option<Option<TradeAction>> {
        (from.screen == self.handle).then(|| self.cell_of_part(host, from, OWN_PARTS.items).map(|cell| TradeAction::TakeItemBack { cell }))
    }

    /// The window in words, for runs without one.
    pub fn summary(&self, host: &InterfaceHost) -> String {
        let Some(trade) = self.trade.as_ref().filter(|_| self.is_shown(host)) else { return "kapalı".to_owned() };
        let side = |offer: &Offer| {
            let items: Vec<String> = offer.items.iter().map(|item| format!("{} x{} (hücre {})", item.vnum, item.properties.count, item.cell)).collect();
            format!("[{}] {} yang, {} won, {} gaya{}", items.join(", "), offer.money(Currency::Gold), offer.money(Currency::Cheque), offer.money(Currency::Gem), if offer.has_accepted { ", kabul" } else { "" })
        };
        format!("açık · {} · ben {} · karşı {}", self.title, side(&trade.own), side(&trade.partner))
    }
}

fn write_side(view: &mut ScreenView, parts: &SideParts, offer: &Offer, items: &[InventoryItem]) {
    let slot_items = items.iter().map(|item| SlotItem {
        height_cells: item.height_cells,
        // A single item shows no number, like the old client.
        count_text: (item.count > 1).then(|| item.count.to_string()),
        tooltip: item.tooltip.clone(),
        ..SlotItem::new(usize::from(item.cell), item.icon_path.clone())
    });
    view.set_slot_items(parts.items, slot_items.collect());
    for (currency, id) in parts.money {
        view.set_text(id, grouped_amount(offer.money(currency)));
    }
    view.set_selected(parts.accept_light, offer.has_accepted);
}

impl ThemedScreen for TradeScreen {
    fn refresh(&self, host: &mut InterfaceHost) {
        let Some(view) = host.desktop.view_mut(self.handle) else { return };
        let nothing = Offer::default();
        let (own, partner) = self.trade.as_ref().map_or((&nothing, &nothing), |trade| (&trade.own, &trade.partner));
        view.set_text(TITLE_ID, self.title.clone());
        write_side(view, &OWN_PARTS, own, &self.own_items);
        write_side(view, &PARTNER_PARTS, partner, &self.partner_items);
        // An acceptance falls only when the table changes; the button comes back then.
        view.set_disabled(ACCEPT_BUTTON_ID, own.has_accepted);
    }
}

#[cfg(test)]
#[path = "../../../../../../tests/unit/client/app/game/screens/trade_screen.rs"]
mod tests;
