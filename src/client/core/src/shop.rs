//! What the server says about the shop the played character looks at (`GC_SHOP`, `CPythonNetworkStream::RecvShopPacket`):
//! the shopkeeper's goods, the end of the visit and why something could not be bought.
//!
//! The server holds a visit open until it is told of its end: until then it answers no click on a shopkeeper.

use hyunasf_protocol::generated::constants::{
    SHOP_SUBHEADER_GC_END, SHOP_SUBHEADER_GC_INVALID_POS, SHOP_SUBHEADER_GC_INVENTORY_FULL, SHOP_SUBHEADER_GC_NOT_ENOUGH_MONEY, SHOP_SUBHEADER_GC_NOT_ENOUGH_MONEY_EX, SHOP_SUBHEADER_GC_OK, SHOP_SUBHEADER_GC_SOLD_OUT, SHOP_SUBHEADER_GC_SOLDOUT,
    SHOP_SUBHEADER_GC_START,
};
use hyunasf_protocol::generated::game_to_client::{Shop, ShopStart};
use hyunasf_protocol::wire::{WireCodec, WireError};

use crate::events::ItemProperties;

/// One thing a shop sells.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ShopOffer {
    /// The cell of the shop window its top lies in; the server is asked for the item by it.
    pub cell: u8,
    pub vnum: u32,
    /// What the whole stack costs in yang, as the shop shows it. A shopkeeper of another empire shows three times the
    /// plain price, which is what the server takes all the same (as the original server does).
    pub price: i64,
    /// What it costs in won, on top of the yang.
    pub cheque: u32,
    /// The stack's size and whatever else can differ between two items of the same vnum.
    pub properties: ItemProperties,
}

/// Why the server did not sell something.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ShopRefusal {
    NotEnoughMoney,
    /// Not enough yang, where the shop also takes something else (`NOT_ENOUGH_MONEY_EX`).
    NotEnoughYang,
    SoldOut,
    InventoryFull,
    InvalidPlace,
}

/// One thing the server says about a shop.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ShopNotice {
    /// The shop of this character opened, with these goods.
    Opened { shopkeeper_vid: u32, offers: Vec<ShopOffer> },
    /// The visit is over.
    Closed,
    /// Something was bought; the item itself comes with the usual item packets.
    Bought,
    Refused(ShopRefusal),
}

impl ShopNotice {
    /// Decodes a complete `GC_SHOP` packet; `None` for a kind of notice the client does not know (shops with tabs and
    /// the shops of players, which this server does not have).
    pub(crate) fn decode(bytes: &[u8]) -> Result<Option<Self>, WireError> {
        let mut input = bytes;
        let refusal = |refusal: ShopRefusal| Some(Self::Refused(refusal));
        Ok(match u32::from(Shop::decode(&mut input)?.subheader) {
            SHOP_SUBHEADER_GC_START => {
                let start = ShopStart::decode(&mut input)?;
                // The cell of an item is its place in the list; a place without an item has no vnum.
                let offers = (0_u8..).zip(&start.items).filter(|(_, item)| item.vnum != 0);
                Some(Self::Opened {
                    shopkeeper_vid: start.owner_vid,
                    offers: offers.map(|(cell, item)| ShopOffer { cell, vnum: item.vnum, price: item.price, cheque: item.cheque, properties: ItemProperties::from_wire(item.count, item.sockets, &item.attr, &Default::default(), item.look) }).collect(),
                })
            }
            SHOP_SUBHEADER_GC_END => Some(Self::Closed),
            SHOP_SUBHEADER_GC_OK => Some(Self::Bought),
            SHOP_SUBHEADER_GC_NOT_ENOUGH_MONEY => refusal(ShopRefusal::NotEnoughMoney),
            SHOP_SUBHEADER_GC_NOT_ENOUGH_MONEY_EX => refusal(ShopRefusal::NotEnoughYang),
            // Two numbers for the same thing: the server says the second one.
            SHOP_SUBHEADER_GC_SOLDOUT | SHOP_SUBHEADER_GC_SOLD_OUT => refusal(ShopRefusal::SoldOut),
            SHOP_SUBHEADER_GC_INVENTORY_FULL => refusal(ShopRefusal::InventoryFull),
            SHOP_SUBHEADER_GC_INVALID_POS => refusal(ShopRefusal::InvalidPlace),
            _ => None,
        })
    }
}

#[cfg(test)]
#[path = "../../../../tests/unit/client/core/shop.rs"]
mod tests;
