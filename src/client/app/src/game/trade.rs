//! The table between two trading players (`PythonExchange.cpp`, `uiexchange.py`): what lies on it, who has accepted, and
//! what the player may lay there. Knows nothing of windows and packets.
//!
//! The table shows what the server says and nothing else. What it would refuse without a word is not asked for: the
//! player hears the reason from here instead ([`LayingRefusal`]).

use glam::Vec2;
use hyunasf_assets::formats::interface_texts::InterfaceTexts;
use hyunasf_client::events::{ItemPlace, ItemProperties};
use hyunasf_client::trade::{Currency, TradeNotice};

/// Each side has a table of its own, 4 cells wide and 3 high (`EXCHANGE_ITEM_MAX_NUM` cells).
const TABLE_COLUMNS: u8 = 4;
const TABLE_ROWS: u8 = 3;
/// Two players farther apart than this do not trade, centimetres (the server's `EXCHANGE_MAX_DISTANCE`). The server says
/// nothing to somebody who asks from farther away.
const FARTHEST_PARTNER: f32 = 1000.0;

/// An item on the table.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct LaidItem {
    /// The table's cell its top lies in, counted row by row.
    pub cell: u8,
    pub vnum: u32,
    /// How many cells it is high.
    pub height: u8,
    pub properties: ItemProperties,
    /// Where an own item lies in the inventory all the while.
    pub place: Option<ItemPlace>,
}

impl LaidItem {
    /// The cells of the table an item of this height covers with its top in `cell`.
    fn cells(cell: u8, height: u8) -> impl Iterator<Item = u16> {
        (0..u16::from(height)).map(move |row| u16::from(cell) + row * u16::from(TABLE_COLUMNS))
    }
}

/// What one of the two offers.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Offer {
    pub items: Vec<LaidItem>,
    gold: i64,
    cheque: i64,
    gem: i64,
    pub has_accepted: bool,
}

impl Offer {
    pub fn money(&self, currency: Currency) -> i64 {
        match currency {
            Currency::Gold => self.gold,
            Currency::Cheque => self.cheque,
            Currency::Gem => self.gem,
        }
    }

    fn set_money(&mut self, currency: Currency, amount: i64) {
        *match currency {
            Currency::Gold => &mut self.gold,
            Currency::Cheque => &mut self.cheque,
            Currency::Gem => &mut self.gem,
        } = amount;
    }

    /// The top cell of the item that covers `cell`.
    fn top_cell_of_item_at(&self, cell: u8) -> Option<u8> {
        self.items.iter().find(|item| LaidItem::cells(item.cell, item.height).any(|covered| covered == u16::from(cell))).map(|item| item.cell)
    }

    /// Whether an item of this height fits into the table with its top in `cell`.
    fn has_room(&self, cell: u8, height: u8) -> bool {
        cell < TABLE_COLUMNS * TABLE_ROWS && LaidItem::cells(cell, height).all(|wanted| u8::try_from(wanted).is_ok_and(|wanted| wanted < TABLE_COLUMNS * TABLE_ROWS && self.top_cell_of_item_at(wanted).is_none()))
    }
}

/// An item the player wants to lay on the table.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct OfferedItem {
    pub place: ItemPlace,
    pub height: u8,
    pub is_worn: bool,
    /// Some items stay with whoever has them (`ITEM_ANTIFLAG_GIVE`).
    pub may_be_given: bool,
    /// The player carries only a part of the stack. The server lays a stack down whole.
    pub is_part_of_stack: bool,
}

/// Why something is not laid on the table.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LayingRefusal {
    /// The other one has accepted what lies there: the table does not change any more.
    PartnerAccepted,
    Worn,
    NotToBeGiven,
    PartOfStack,
    AlreadyOnTable,
    NoRoom,
    /// Each currency is laid down once in a trade.
    MoneyAlreadyLaid,
}

impl LayingRefusal {
    /// What the chat tells the player. The old client says something about three of them; the others have a sentence of
    /// this client, because the old one and the server stay silent.
    pub fn text(self, texts: &InterfaceTexts) -> &str {
        let of_the_old_client = |key: &'static str| texts.get(key).unwrap_or(key);
        match self {
            Self::Worn => of_the_old_client("EXCHANGE_FAILURE_EQUIP_ITEM"),
            Self::NotToBeGiven => of_the_old_client("EXCHANGE_CANNOT_GIVE"),
            Self::MoneyAlreadyLaid => of_the_old_client("EXCHANGE_CANT_EDIT_MONEY"),
            Self::PartnerAccepted => "Karşı taraf kabul etti: masadakiler artık değişmez.",
            Self::PartOfStack => "Yığın masaya bütün olarak konur; bir kısmını vermek için önce çantada ayır.",
            Self::AlreadyOnTable => "Bu eşya zaten masada.",
            Self::NoRoom => "Eşya masanın bu yerine sığmıyor.",
        }
    }
}

/// What the chat says when the player does something else with an item that lies on the table.
pub const OFFERED_ITEM_TEXT: &str = "Bu eşya masada: ticaret bitene kadar başka bir şey yapılamaz.";
/// What the chat says when the player to trade with stands too far away.
pub const PARTNER_TOO_FAR_TEXT: &str = "Ticaret için oyuncuya yaklaş.";
/// What the popup says when the asked player trades with somebody else.
pub const PARTNER_IS_BUSY_TEXT: &str = "Oyuncu şu anda başka biriyle ticaret yapıyor.";

/// What the popup says when the purse does not hold the money that was to be laid down. The old client only writes it to
/// its log.
pub fn too_little_text(currency: Currency, texts: &InterfaceTexts) -> &str {
    match currency {
        Currency::Gold => texts.get("SHOP_NOT_ENOUGH_MONEY_EX").unwrap_or("Yeterli Yang'a sahip değilsin."),
        Currency::Cheque => "Yeterli Won'a sahip değilsin.",
        Currency::Gem => texts.get("CUBE_NOT_ENOUGH_GEM").unwrap_or("Yetersiz Gaya."),
    }
}

/// The name of a currency, over the question how much of it.
pub fn currency_name(currency: Currency, texts: &InterfaceTexts) -> &str {
    match currency {
        Currency::Gold => texts.get("CHEQUE_SYSTEM_UNIT_YANG").unwrap_or("Yang"),
        Currency::Cheque => texts.get("CHEQUE_SYSTEM_UNIT_WON").unwrap_or("Won"),
        Currency::Gem => texts.get("GEM_SYSTEM_NAME").unwrap_or("Gaya"),
    }
}

/// Whether two players stand near enough to each other to trade.
pub fn is_within_reach(own_position: Vec2, partner_position: Vec2) -> bool {
    own_position.distance(partner_position) < FARTHEST_PARTNER
}

/// An open trade.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Trade {
    pub partner_vid: u32,
    pub own: Offer,
    pub partner: Offer,
}

impl Trade {
    /// An empty table with the player `partner_vid`.
    pub fn with(partner_vid: u32) -> Self {
        Self { partner_vid, own: Offer::default(), partner: Offer::default() }
    }

    fn side(&mut self, is_own: bool) -> &mut Offer {
        if is_own { &mut self.own } else { &mut self.partner }
    }

    /// Takes in what the server says about the table. `height_of` tells how many cells an item is high. Notices that are
    /// not about the table change nothing.
    pub fn apply(&mut self, notice: &TradeNotice, height_of: impl Fn(u32) -> u8) {
        match *notice {
            TradeNotice::ItemLaid { is_own, cell, vnum, properties, place } => {
                let items = &mut self.side(is_own).items;
                items.retain(|item| item.cell != cell);
                items.push(LaidItem { cell, vnum, height: height_of(vnum).max(1), properties, place });
            }
            TradeNotice::ItemTakenBack { is_own, cell } => self.side(is_own).items.retain(|item| item.cell != cell),
            TradeNotice::MoneyLaid { is_own, currency, amount } => self.side(is_own).set_money(currency, amount),
            TradeNotice::AcceptanceChanged { is_own, has_accepted } => self.side(is_own).has_accepted = has_accepted,
            TradeNotice::Opened { .. } | TradeNotice::Closed | TradeNotice::PartnerIsBusy | TradeNotice::TooLittle(_) => {}
        }
    }

    /// Where the own items on the table lie in the inventory: nothing else is done with them until the trade is over.
    pub fn offered_places(&self) -> impl Iterator<Item = ItemPlace> {
        self.own.items.iter().filter_map(|item| item.place)
    }

    fn check_table(&self) -> Result<(), LayingRefusal> {
        if self.partner.has_accepted { Err(LayingRefusal::PartnerAccepted) } else { Ok(()) }
    }

    /// Whether `item` can be laid on the table with its top in `cell`.
    pub fn check_item(&self, item: OfferedItem, cell: u8) -> Result<(), LayingRefusal> {
        self.check_table()?;
        let refusals = [
            (item.is_worn, LayingRefusal::Worn),
            (!item.may_be_given, LayingRefusal::NotToBeGiven),
            (self.offered_places().any(|place| place == item.place), LayingRefusal::AlreadyOnTable),
            (item.is_part_of_stack, LayingRefusal::PartOfStack),
            (!self.own.has_room(cell, item.height.max(1)), LayingRefusal::NoRoom),
        ];
        refusals.into_iter().find(|(applies, _)| *applies).map_or(Ok(()), |(_, refusal)| Err(refusal))
    }

    /// Whether some of this currency can still be laid on the table.
    pub fn check_money(&self, currency: Currency) -> Result<(), LayingRefusal> {
        self.check_table()?;
        if self.own.money(currency) > 0 { Err(LayingRefusal::MoneyAlreadyLaid) } else { Ok(()) }
    }

    /// Whether the own item in `cell` can be taken back. `None` when nothing lies there; otherwise its top cell.
    pub fn check_taking_back(&self, cell: u8) -> Option<Result<u8, LayingRefusal>> {
        let top_cell = self.own.top_cell_of_item_at(cell)?;
        Some(self.check_table().map(|()| top_cell))
    }
}

#[cfg(test)]
#[path = "../../../../../tests/unit/client/app/game/trade.rs"]
mod tests;
