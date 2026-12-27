//! The question before something is bought from or sold to a shopkeeper (`uishop.py` `AskBuyItem`,
//! `uiinventory.py` `__SellItem`). It names the item, how many of it, and the price.
//!
//! The old client sells what is worth little without asking when it is carried onto the shop (`player.IsValuableItem`);
//! here every sale is asked about (the user's wish, 2026-12-27).

use anyhow::Result;
use hyunasf_assets::formats::interface_texts::TextArgument;
use hyunasf_ui::InterfaceEvent;

use super::ThemedScreen;
use super::dialog_screen::{DialogAnswer, DialogScreen, QUESTION};
use super::item_drop_question::QuestionedItem;
use super::money_screen::grouped_amount;
use crate::interface_host::InterfaceHost;

/// What the user is asked to agree to.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Deal {
    /// Buying what lies in this cell of the shop.
    Buy { cell: u8 },
    /// Selling `count` of this item of the inventory window.
    Sell { item: QuestionedItem, count: u16 },
}

/// What a deal is about, in the words of the question.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DealTerms<'name> {
    pub item_name: &'name str,
    pub count: u16,
    pub price: i64,
    /// The part of the price in won, on top of the yang.
    pub cheque: u32,
}

impl Deal {
    /// The question for a single item (its name, the price), and for a stack (its name, how many, the price); something
    /// that costs won as well has the won before the yang.
    fn text_key(self, terms: DealTerms<'_>) -> &'static str {
        match (self, terms.count > 1, terms.cheque > 0) {
            (Self::Buy { .. }, false, false) => "DO_YOU_BUY_ITEM1",
            (Self::Buy { .. }, true, false) => "DO_YOU_BUY_ITEM2",
            (Self::Buy { .. }, false, true) => "DO_YOU_BUY_ITEM3",
            (Self::Buy { .. }, true, true) => "DO_YOU_BUY_ITEM4",
            (Self::Sell { .. }, false, _) => "DO_YOU_SELL_ITEM1",
            (Self::Sell { .. }, true, _) => "DO_YOU_SELL_ITEM2",
        }
    }
}

pub struct ShopQuestion {
    dialog: DialogScreen,
    /// What the open question is about; `None` while nothing is asked.
    asked_deal: Option<Deal>,
}

impl ShopQuestion {
    /// Reads the question's dialog from the theme in use; it starts hidden.
    pub fn open(host: &mut InterfaceHost) -> Result<Self> {
        Ok(Self { dialog: DialogScreen::open(host, &QUESTION)?, asked_deal: None })
    }

    pub fn asked_deal(&self) -> Option<Deal> {
        self.asked_deal
    }

    /// Asks the user whether to make this deal. A question still open is replaced.
    pub fn ask(&mut self, host: &mut InterfaceHost, deal: Deal, terms: DealTerms<'_>) {
        let (count, price, cheque) = (terms.count.to_string(), grouped_amount(terms.price), grouped_amount(i64::from(terms.cheque)));
        let arguments = [Some(terms.item_name), (terms.count > 1).then_some(&count), (terms.cheque > 0).then_some(&cheque), Some(&price)];
        let arguments: Vec<TextArgument<'_>> = arguments.into_iter().flatten().map(TextArgument::Text).collect();
        // Without the translation the name and the price still say what the buttons are about.
        let message = host.texts().format(deal.text_key(terms), &arguments).unwrap_or_else(|| format!("{} · {price} Yang", terms.item_name));
        self.asked_deal = Some(deal);
        self.dialog.ask(host, message);
    }

    /// Takes the question back: the shop closed, or the item is no longer what it was.
    pub fn withdraw(&mut self, host: &mut InterfaceHost) {
        self.asked_deal = None;
        self.dialog.close(host);
    }

    /// Acts on something the user did; events of other screens are ignored. Returns the deal the user agreed to.
    pub fn handle_event(&mut self, host: &mut InterfaceHost, event: &InterfaceEvent) -> Option<Deal> {
        let answer = self.dialog.handle_event(host, event)?;
        self.asked_deal.take().filter(|_| answer == DialogAnswer::Accept)
    }

    /// What the open question says, for runs without a window.
    pub fn message(&self) -> Option<&str> {
        self.asked_deal.map(|_| self.dialog.message())
    }
}

impl ThemedScreen for ShopQuestion {
    fn refresh(&self, host: &mut InterfaceHost) {
        self.dialog.refresh(host);
    }
}

#[cfg(test)]
#[path = "../../../../../../tests/unit/client/app/game/screens/shop_question.rs"]
mod tests;
