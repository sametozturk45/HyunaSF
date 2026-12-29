//! The trade window between two players (`CG_EXCHANGE`, `GC_EXCHANGE`; `CPythonNetworkStream::RecvExchangePacket` and the
//! `SendExchange...Packet` functions): what the server says about it and what it can be asked for.
//!
//! The server keeps the table: what a player asks for shows only once the server says so, to both sides alike.

use hyunasf_protocol::generated::client_to_game::Exchange as ClientExchange;
use hyunasf_protocol::generated::common_packets::Exchange;
use hyunasf_protocol::generated::constants::{
    EXCHANGE_SUBHEADER_CG_ACCEPT, EXCHANGE_SUBHEADER_CG_CANCEL, EXCHANGE_SUBHEADER_CG_CHEQUE_ADD, EXCHANGE_SUBHEADER_CG_ELK_ADD, EXCHANGE_SUBHEADER_CG_GEM_ADD, EXCHANGE_SUBHEADER_CG_ITEM_ADD, EXCHANGE_SUBHEADER_CG_ITEM_DEL, EXCHANGE_SUBHEADER_CG_START,
    EXCHANGE_SUBHEADER_GC_ACCEPT, EXCHANGE_SUBHEADER_GC_ALREADY, EXCHANGE_SUBHEADER_GC_CHEQUE_ADD, EXCHANGE_SUBHEADER_GC_END, EXCHANGE_SUBHEADER_GC_GEM_ADD, EXCHANGE_SUBHEADER_GC_GOLD_ADD, EXCHANGE_SUBHEADER_GC_ITEM_ADD, EXCHANGE_SUBHEADER_GC_ITEM_DEL,
    EXCHANGE_SUBHEADER_GC_LESS_CHEQUE, EXCHANGE_SUBHEADER_GC_LESS_GEM, EXCHANGE_SUBHEADER_GC_LESS_GOLD, EXCHANGE_SUBHEADER_GC_START,
};
use hyunasf_protocol::generated::headers::client_to_game as header;
use hyunasf_protocol::wire::{WireCodec, WireError};

use crate::events::{ItemPlace, ItemProperties};

/// What can be laid on the table besides items.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Currency {
    /// Yang.
    Gold,
    /// Won.
    Cheque,
    /// Gaya.
    Gem,
}

/// One thing the server says about a trade. `is_own` says whose side of the table it is about.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TradeNotice {
    /// The window opens, for both at once: nobody is asked first.
    Opened { partner_vid: u32 },
    /// An item lies on the table with its top in this cell. `place` is where the own item lies in the inventory all the
    /// while; the other side's place is nobody's business.
    ItemLaid { is_own: bool, cell: u8, vnum: u32, properties: ItemProperties, place: Option<ItemPlace> },
    ItemTakenBack { is_own: bool, cell: u8 },
    MoneyLaid { is_own: bool, currency: Currency, amount: i64 },
    /// A side accepted the deal, or its acceptance fell because the table changed.
    AcceptanceChanged { is_own: bool, has_accepted: bool },
    /// The trade is over, whether anything changed hands or not.
    Closed,
    /// The asked player trades with somebody else.
    PartnerIsBusy,
    /// The own purse does not hold what was to be laid on the table.
    TooLittle(Currency),
}

impl TradeNotice {
    /// Decodes a complete `GC_EXCHANGE` packet; `None` for a kind of notice the client does not know, and for one about a
    /// cell or a player no number stands for.
    pub(crate) fn decode(bytes: &[u8]) -> Result<Option<Self>, WireError> {
        let packet = Exchange::decode(&mut &bytes[..])?;
        let is_own = packet.is_me != 0;
        let money = |currency: Currency| Some(Self::MoneyLaid { is_own, currency, amount: packet.arg1 });
        Ok(match u32::from(packet.sub_header) {
            EXCHANGE_SUBHEADER_GC_START => u32::try_from(packet.arg1).ok().map(|partner_vid| Self::Opened { partner_vid }),
            EXCHANGE_SUBHEADER_GC_ITEM_ADD => u8::try_from(packet.arg2.cell).ok().zip(u32::try_from(packet.arg1).ok()).map(|(cell, vnum)| Self::ItemLaid {
                is_own,
                cell,
                vnum,
                // The packet's count is wider than that of any stack.
                properties: ItemProperties::from_wire(i16::try_from(packet.arg3).unwrap_or(i16::MAX), packet.sockets, &packet.attr, &Default::default(), packet.look),
                place: is_own.then(|| ItemPlace::from_wire(&packet.arg4)),
            }),
            EXCHANGE_SUBHEADER_GC_ITEM_DEL => u8::try_from(packet.arg1).ok().map(|cell| Self::ItemTakenBack { is_own, cell }),
            EXCHANGE_SUBHEADER_GC_GOLD_ADD => money(Currency::Gold),
            EXCHANGE_SUBHEADER_GC_CHEQUE_ADD => money(Currency::Cheque),
            EXCHANGE_SUBHEADER_GC_GEM_ADD => money(Currency::Gem),
            EXCHANGE_SUBHEADER_GC_ACCEPT => Some(Self::AcceptanceChanged { is_own, has_accepted: packet.arg1 != 0 }),
            EXCHANGE_SUBHEADER_GC_END => Some(Self::Closed),
            EXCHANGE_SUBHEADER_GC_ALREADY => Some(Self::PartnerIsBusy),
            EXCHANGE_SUBHEADER_GC_LESS_GOLD => Some(Self::TooLittle(Currency::Gold)),
            EXCHANGE_SUBHEADER_GC_LESS_CHEQUE => Some(Self::TooLittle(Currency::Cheque)),
            EXCHANGE_SUBHEADER_GC_LESS_GEM => Some(Self::TooLittle(Currency::Gem)),
            _ => None,
        })
    }
}

/// What the player asks of the server about a trade.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TradeRequest {
    /// Trade with the player `vid`.
    Start { vid: u32 },
    /// Lay the whole item at `place` on the table, its top in the table's cell `cell`.
    LayItem { place: ItemPlace, cell: u8 },
    /// Take the own item whose top lies in `cell` back from the table. (The old client has no way to ask for this.)
    TakeItemBack { cell: u8 },
    /// Lay money on the table: each currency once in a trade.
    LayMoney { currency: Currency, amount: i64 },
    /// Accept the deal as it lies there. An acceptance is taken back only by changing the table.
    Accept,
    /// End the trade.
    Cancel,
}

impl TradeRequest {
    pub(crate) fn to_wire_bytes(self) -> Vec<u8> {
        let of = |sub_header: u32, arg1: i64| ClientExchange { header: header::EXCHANGE, sub_header: sub_header as u8, arg1, ..ClientExchange::default() };
        match self {
            Self::Start { vid } => of(EXCHANGE_SUBHEADER_CG_START, i64::from(vid)),
            Self::LayItem { place, cell } => ClientExchange { arg2: cell, pos: place.to_wire(), ..of(EXCHANGE_SUBHEADER_CG_ITEM_ADD, 0) },
            Self::TakeItemBack { cell } => of(EXCHANGE_SUBHEADER_CG_ITEM_DEL, i64::from(cell)),
            Self::LayMoney { currency: Currency::Gold, amount } => of(EXCHANGE_SUBHEADER_CG_ELK_ADD, amount),
            Self::LayMoney { currency: Currency::Cheque, amount } => of(EXCHANGE_SUBHEADER_CG_CHEQUE_ADD, amount),
            Self::LayMoney { currency: Currency::Gem, amount } => of(EXCHANGE_SUBHEADER_CG_GEM_ADD, amount),
            Self::Accept => of(EXCHANGE_SUBHEADER_CG_ACCEPT, 0),
            Self::Cancel => of(EXCHANGE_SUBHEADER_CG_CANCEL, 0),
        }
        .to_wire_bytes()
    }
}

#[cfg(test)]
#[path = "../../../../tests/unit/client/core/trade.rs"]
mod tests;
