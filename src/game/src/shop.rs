//! NPC shops (original `CShop`, `CShopManager`): what a shopkeeper sells, and what buying from and selling to
//! it does to the player.
//!
//! A shop is a window of 5 columns and 9 rows (the same grid as the inventory pages); items that are two or three
//! rows tall take that many cells. The packets follow the original byte for byte.

use hyunasf_protocol::generated::common_packets::ShopItem;
use hyunasf_protocol::generated::constants::{ITEM_ANTIFLAG_SELL, ITEM_FLAG_COUNT_PER_1GOLD};
use hyunasf_protocol::generated::game_to_client::ShopStart;
use hyunasf_protocol::generated::headers::game_to_client;
use hyunasf_protocol::generated::tables::{ItemTable, ShopTable};
use hyunasf_protocol::generated::game_to_client::Shop;
use hyunasf_protocol::wire::WireCodec;

use crate::boot_tables::BootTables;
use crate::inventory::{self, ItemChange, WINDOW_INVENTORY};
use crate::item_ids::ItemIdAllocator;
use crate::player_character::PlayerCharacter;

/// Cells of the shop window (original `CGrid(5, 9)`), and how many of them the client can show items in
/// (original `SHOP_HOST_ITEM_MAX_NUM`).
const SHOP_COLUMNS: usize = 5;
const SHOP_ROWS: usize = 9;
pub const SHOP_ITEM_SLOT_COUNT: usize = 40;
/// How far from the shopkeeper a player may open the shop, and keep buying (original `SHOP_MAX_DISTANCE`, `Buy`).
pub const SHOP_START_DISTANCE_UNITS: i32 = 1000;
pub const SHOP_TRADE_DISTANCE_UNITS: i32 = 2000;
/// The most gold a purse may hold (original `GOLD_MAX`).
const GOLD_LIMIT: i64 = 2_000_000_000;
/// What a shopkeeper pays for an item: a fifth of the item's shop price.
const SELL_PRICE_DIVIDER: i64 = 5;

/// Sub headers of `GC_SHOP` (original `EPacketShopSubHeaders`).
pub mod answer {
    pub const START: u8 = 0;
    pub const END: u8 = 1;
    pub const OK: u8 = 4;
    pub const NOT_ENOUGH_MONEY: u8 = 5;
    pub const INVENTORY_FULL: u8 = 7;
    pub const INVALID_POS: u8 = 8;
    pub const SOLD_OUT: u8 = 9;
}

/// Sub headers of `CG_SHOP`.
pub mod request {
    pub const END: i16 = 0;
    pub const BUY: i16 = 1;
    pub const SELL: i16 = 2;
    pub const SELL2: i16 = 3;
}

/// One thing a shop sells.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ShopSlot {
    pub vnum: u32,
    pub count: i16,
    pub price: i64,
    /// Price in cheques (a second currency this server does not have yet; such items cannot be bought).
    pub cheque: u32,
}

/// The shop of one NPC with its items laid out in the window.
#[derive(Debug, Clone)]
pub struct NpcShop {
    pub vnum: u32,
    slots: Vec<Option<ShopSlot>>,
}

impl NpcShop {
    /// Lays the items of a shop table out in the window (original `CShop::Create` and `SetShopItems`).
    pub fn from_table(table: &ShopTable, tables: &BootTables) -> Self {
        let mut slots = vec![None; SHOP_ITEM_SLOT_COUNT];
        let mut taken = [false; SHOP_COLUMNS * SHOP_ROWS];
        for entry in table.items.iter().take_while(|entry| entry.vnum != 0) {
            let Some(proto) = tables.item(entry.vnum) else { continue };
            let Some(position) = find_blank(&taken, usize::from(proto.size.max(1))) else { continue };
            for row in 0..usize::from(proto.size.max(1)) {
                taken[position + row * SHOP_COLUMNS] = true;
            }
            if let Some(slot) = slots.get_mut(position) {
                *slot = Some(ShopSlot { vnum: entry.vnum, count: entry.count, price: price_of(proto, i64::from(entry.count)), cheque: entry.cheque });
            }
        }
        Self { vnum: table.vnum, slots }
    }

    pub fn slot(&self, position: usize) -> Option<ShopSlot> {
        self.slots.get(position).copied().flatten()
    }

    /// `GC_SHOP / START`: the whole window. Players of another empire than the shopkeeper's see prices three times
    /// as high (original `AddGuest`; what is charged stays the plain price).
    pub fn start_packet(&self, owner_vid: u32, other_empire: bool) -> Vec<u8> {
        let mut start = ShopStart { owner_vid, ..ShopStart::default() };
        for (position, slot) in self.slots.iter().enumerate() {
            let Some(slot) = slot else { continue };
            start.items[position] = ShopItem { vnum: slot.vnum, price: if other_empire { slot.price * 3 } else { slot.price }, count: slot.count, ..ShopItem::default() };
        }
        let mut bytes = shop_header(answer::START, <ShopStart as WireCodec>::WIRE_SIZE);
        bytes.extend(start.to_wire_bytes());
        bytes
    }
}

/// `GC_SHOP` with only a sub header (end, buy answers).
pub fn answer_packet(subheader: u8) -> Vec<u8> {
    shop_header(subheader, 0)
}

fn shop_header(subheader: u8, body_length: usize) -> Vec<u8> {
    Shop { header: game_to_client::SHOP, size: (<Shop as WireCodec>::WIRE_SIZE + body_length) as u16, subheader }.to_wire_bytes()
}

/// The first cell where an item `height` rows tall fits (original `CGrid::FindBlank`).
fn find_blank(taken: &[bool], height: usize) -> Option<usize> {
    (0..taken.len()).find(|&position| {
        let row = position / SHOP_COLUMNS;
        row + height <= SHOP_ROWS && (0..height).all(|offset| !taken[position + offset * SHOP_COLUMNS])
    })
}

/// What a shop asks for `count` of an item (original `SetShopItems`).
fn price_of(proto: &ItemTable, count: i64) -> i64 {
    let gold = i64::from(proto.gold);
    if proto.flags & ITEM_FLAG_COUNT_PER_1GOLD != 0 {
        if gold == 0 { count } else { count / gold }
    } else {
        gold * count
    }
}

/// Buying one slot of a shop (original `CShop::Buy`). On success the gold is paid, the item is in the inventory,
/// and the change holds everything the client and the db service have to hear. On refusal: the sub header of the answer.
pub fn buy(character: &mut PlayerCharacter, slot: ShopSlot, item_ids: &ItemIdAllocator, tables: &BootTables, random: &mut fastrand::Rng) -> Result<ItemChange, u8> {
    // Like the original build (`ENABLE_SHOP_USE_CHEQUE`), only a negative price is refused: an item that costs 0 yang
    // is free. Items priced in cheques cannot be paid for, nobody has cheques here.
    if slot.price < 0 || slot.cheque > 0 || i64::from(character.gold()) < slot.price {
        return Err(answer::NOT_ENOUGH_MONEY);
    }
    if tables.item(slot.vnum).is_none() {
        return Err(answer::SOLD_OUT);
    }
    // A bought item is new, without the magic chance (original `CShop::Buy` -> `CreateItem`).
    let (packets, saves) = character.give_new_item(slot.vnum, u32::try_from(slot.count).unwrap_or(1), crate::item_attributes::NewItemBonuses::Addon, item_ids, Some(tables), random).map_err(|_| answer::INVENTORY_FULL)?;
    character.add_gold(-slot.price);
    let mut change = ItemChange { packets, saves, ..ItemChange::default() };
    change.packets.push(character.points_packet().to_wire_bytes());
    Ok(change)
}

/// Why a shopkeeper does not take an item.
#[derive(Debug, PartialEq, Eq)]
pub enum SellRefusal {
    /// Nothing is there (or the item may not be sold): the original says nothing.
    Silent,
    /// The purse would hold too much gold.
    PurseFull,
}

/// Selling `count` of the item at `cell` of the inventory to a shopkeeper (original `CShopManager::Sell`);
/// `count` 0 means all of it. Returns what changed and the gold paid.
pub fn sell(character: &mut PlayerCharacter, cell: u16, count: u32, tables: &BootTables) -> Result<(ItemChange, i64), SellRefusal> {
    let slot = (WINDOW_INVENTORY, cell);
    let item = character.inventory.get(slot).cloned().ok_or(SellRefusal::Silent)?;
    let proto = tables.item(item.vnum).ok_or(SellRefusal::Silent)?;
    if proto.anti_flags & ITEM_ANTIFLAG_SELL != 0 || character.vitals.is_dead() {
        return Err(SellRefusal::Silent);
    }
    let count = if count == 0 || count > item.count { item.count } else { count };
    let shop_price = i64::from(proto.shop_buy_price);
    let paid = if proto.flags & ITEM_FLAG_COUNT_PER_1GOLD != 0 {
        if shop_price == 0 { i64::from(count) } else { i64::from(count) / shop_price }
    } else {
        shop_price * i64::from(count)
    } / SELL_PRICE_DIVIDER;
    if i64::from(character.gold()) + paid >= GOLD_LIMIT {
        return Err(SellRefusal::PurseFull);
    }
    let mut change = ItemChange::default();
    let mut item = character.inventory.take(slot).expect("the item was just found");
    if count == item.count {
        change.destroys.push(item.id);
        change.packets.push(inventory::item_delete_packet(slot).to_wire_bytes());
    } else {
        item.count -= count;
        change.packets.push(inventory::item_set_packet(&item, Some(tables)).to_wire_bytes());
        character.inventory.put(item.clone());
        change.saves.push(item);
    }
    character.add_gold(paid);
    change.packets.push(character.points_packet().to_wire_bytes());
    Ok((change, paid))
}

#[cfg(test)]
#[path = "../../../tests/unit/game/shop.rs"]
mod tests;
