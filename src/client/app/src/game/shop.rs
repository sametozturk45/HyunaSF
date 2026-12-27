//! Trading with a shopkeeper (`uishop.py`): what the player means by choosing an item, what a shopkeeper pays, what the
//! prices read like and how far the character may walk. Knows nothing of windows and packets.
//!
//! The server has the last word on every deal: it takes the plain price whatever the shop shows, and works out what it
//! pays by itself. What is worked out here is only shown.

use glam::Vec2;
use hyunasf_assets::formats::client_proto::ClientItemDetails;
use hyunasf_assets::formats::interface_texts::{InterfaceTexts, TextArgument};
use hyunasf_client::shop::{ShopOffer, ShopRefusal};
use hyunasf_protocol::generated::constants::{ITEM_ANTIFLAG_SELL, ITEM_FLAG_COUNT_PER_1GOLD};
use hyunasf_ui::TooltipLine;

use super::item_tooltip::line_class;
use super::screens::money_screen::grouped_amount;

/// The character may walk this far from where the shop opened, along either axis, before the visit ends
/// (`USE_SHOP_LIMIT_RANGE`), centimetres.
const FARTHEST_WALK: f32 = 1000.0;
/// A shopkeeper pays a fifth of an item's sell price (the old client's `itemPrice /= 5`; the server does the same).
const SALE_PRICE_DIVIDER: i64 = 5;

/// The heading over a price, and the two currencies (`%s`: the grouped amount).
const PRICE_HEADING_KEY: &str = "CHEQUE_SYSTEM_SELL_PRICE";
const YANG_KEY: &str = "CHEQUE_SYSTEM_YANG";
const WON_KEY: &str = "CHEQUE_SYSTEM_WON";
/// What the tooltip of an item says that no shopkeeper takes.
const NOT_FOR_SALE_KEY: &str = "TOOLTIP_ANTI_SELL";

/// What choosing an item means while one of the shop's two buttons is down (the old client's `app.BUY` and `app.SELL`
/// cursors). With neither down an item is carried as everywhere else.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TradeMode {
    /// A click on something in the shop asks whether to buy it.
    Buy,
    /// A click on something in the bag asks whether to sell it.
    Sell,
}

impl TradeMode {
    /// What the chat says when the mode begins, and when the player chooses something it is not about.
    pub fn hint_key(self) -> &'static str {
        match self {
            Self::Buy => "SHOP_BUY_INFO",
            Self::Sell => "SHOP_SELL_INFO",
        }
    }
}

/// What a shopkeeper gives for a stack of an item; `None` for an item nobody takes (`ITEM_ANTIFLAG_SELL`).
pub fn sale_price(details: &ClientItemDetails, count: u16) -> Option<i64> {
    if details.anti_flags & ITEM_ANTIFLAG_SELL != 0 {
        return None;
    }
    let (unit_price, count) = (i64::from(details.sell_price), i64::from(count));
    // Of the cheapest things several go for one yang; their price says how many.
    let price = if details.flags & ITEM_FLAG_COUNT_PER_1GOLD == 0 { unit_price * count } else { count / unit_price.max(1) };
    Some(price / SALE_PRICE_DIVIDER)
}

fn priced_text(texts: &InterfaceTexts, key: &str, amount: i64) -> String {
    let amount = grouped_amount(amount);
    texts.format(key, &[TextArgument::Text(&amount)]).unwrap_or(amount)
}

fn heading(texts: &InterfaceTexts) -> TooltipLine {
    TooltipLine::classed(texts.get(PRICE_HEADING_KEY).unwrap_or(PRICE_HEADING_KEY), line_class::CONDITION)
}

/// What the tooltip of something in a shop ends with: its price (`AppendCheque`, `AppendPrice`).
///
/// The old client has three shades for a price, by how high it is; here every price has the one of an item's condition,
/// so that a theme needs no new classes.
pub fn offer_price_lines(offer: &ShopOffer, texts: &InterfaceTexts) -> Vec<TooltipLine> {
    let won = (offer.cheque > 0).then(|| TooltipLine::classed(priced_text(texts, WON_KEY, i64::from(offer.cheque)), line_class::CONDITION));
    let yang = TooltipLine::classed(priced_text(texts, YANG_KEY, offer.price), line_class::CONDITION);
    [TooltipLine::gap(), heading(texts)].into_iter().chain(won).chain([yang]).collect()
}

/// What the tooltip of an item in the bag begins with while a shop is open: what the shopkeeper gives for it
/// (`AppendSellingPrice`).
pub fn sale_price_lines(price: Option<i64>, texts: &InterfaceTexts) -> Vec<TooltipLine> {
    let offered = match price {
        Some(price) => TooltipLine::classed(priced_text(texts, YANG_KEY, price), line_class::CONDITION),
        None => TooltipLine::classed(texts.get(NOT_FOR_SALE_KEY).unwrap_or(NOT_FOR_SALE_KEY), line_class::DISABLED),
    };
    vec![heading(texts), offered, TooltipLine::gap()]
}

/// The text that tells the player why nothing was bought (`SHOP_ERROR_DICT`).
pub fn refusal_text_key(refusal: ShopRefusal) -> &'static str {
    match refusal {
        ShopRefusal::NotEnoughMoney => "SHOP_NOT_ENOUGH_MONEY",
        ShopRefusal::NotEnoughYang => "SHOP_NOT_ENOUGH_MONEY_EX",
        ShopRefusal::SoldOut => "SHOP_SOLDOUT",
        ShopRefusal::InventoryFull => "SHOP_INVENTORY_FULL",
        ShopRefusal::InvalidPlace => "SHOP_INVALID_POS",
    }
}

/// Whether a character at `position` has left the shop that opened when it stood at `opened_at`.
pub fn has_walked_away(opened_at: Vec2, position: Vec2) -> bool {
    (position - opened_at).abs().max_element() > FARTHEST_WALK
}

#[cfg(test)]
#[path = "../../../../../tests/unit/client/app/game/shop.rs"]
mod tests;
