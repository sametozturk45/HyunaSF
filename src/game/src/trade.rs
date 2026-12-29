//! Trading between two players (original `exchange.cpp`: `CExchange`, `CHARACTER::ExchangeStart`).
//!
//! What lies on the table is kept in one place, the [`TradeRegistry`], which both connections share; what a character
//! owns stays with its own connection. An offered item therefore never leaves the inventory before the deal is done: it
//! is only marked there ([`crate::inventory::Inventory::set_offered`]) so that nothing else is done with it.
//!
//! The deal itself is all or nothing. When both have accepted, the connection of the second one checks its own side
//! and hands the deal to the other connection, which checks its side, answers and carries it out in one step; only
//! after a "yes" the first one carries it out too, and it does nothing else while it waits (`connection::trading`).
//! Each side checks against the offers as they were shown, so an item that changed in the meantime ends the trade.

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::sync::{Arc, Mutex};

use hyunasf_protocol::generated::common_packets::Exchange;
use hyunasf_protocol::generated::constants::{
    CHEQUE_MAX, EXCHANGE_SUBHEADER_GC_ACCEPT, EXCHANGE_SUBHEADER_GC_ALREADY, EXCHANGE_SUBHEADER_GC_CHEQUE_ADD, EXCHANGE_SUBHEADER_GC_END, EXCHANGE_SUBHEADER_GC_GEM_ADD, EXCHANGE_SUBHEADER_GC_GOLD_ADD,
    EXCHANGE_SUBHEADER_GC_ITEM_ADD, EXCHANGE_SUBHEADER_GC_ITEM_DEL, EXCHANGE_SUBHEADER_GC_LESS_CHEQUE, EXCHANGE_SUBHEADER_GC_LESS_GEM, EXCHANGE_SUBHEADER_GC_LESS_GOLD, EXCHANGE_SUBHEADER_GC_START, GEM_MAX, GOLD_MAX,
    ITEM_ANTIFLAG_GIVE, RESERVED_WINDOW,
};
use hyunasf_protocol::generated::headers::game_to_client;
use hyunasf_protocol::generated::tables::{ItemPos, PlayerItem};
use hyunasf_protocol::wire::WireCodec;
use tokio::sync::oneshot;

use crate::block_mode::BlockMode;
use crate::boot_tables::BootTables;
use crate::emotions::approximate_distance;
use crate::inventory::{self, Inventory, ItemChange, Slot, WINDOW_EQUIPMENT};
use crate::player_character::PlayerCharacter;
use crate::world::Delivery;

/// Two players this far apart do not trade (original `EXCHANGE_MAX_DISTANCE`).
pub const TRADE_DISTANCE_UNITS: i32 = 1000;
/// The table of one side: cells in a row, and rows (original `CGrid(4, 3)`; `EXCHANGE_ITEM_MAX_NUM` is their product).
const TABLE_COLUMNS: u8 = 4;
const TABLE_ROWS: u8 = 3;

/// The purse of who asks is full.
pub const OWN_PURSE_FULL_LINE: &str = "[LS;663]";
/// Who asks has a shop open.
pub const OWN_WINDOW_OPEN_LINE: &str = "[LS;664]";
/// The other one has a shop open.
pub const OTHER_WINDOW_OPEN_LINE: &str = "[LS;895]";
/// The other one refuses trades (`/setblockmode`).
pub const TRADE_REFUSED_LINE: &str = "[LS;896]";
/// The item may not be given away.
pub const NOT_TO_GIVE_LINE: &str = "[LS;710]";
/// A shop does not open during a trade (original `CShopManager::StartShopping`).
pub const NO_SHOP_DURING_TRADE_LINE: &str = "[LS;876]";

/// The kinds of money a trade knows.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Currency {
    Gold,
    /// Won.
    Cheque,
    /// Gaya.
    Gem,
}

impl Currency {
    const ALL: [Self; 3] = [Self::Gold, Self::Cheque, Self::Gem];

    /// A purse that would hold this much or more takes nothing (original `GOLD_MAX`, `CHEQUE_MAX`, `GEM_MAX`).
    fn limit(self) -> i64 {
        i64::from(match self {
            Self::Gold => GOLD_MAX,
            Self::Cheque => CHEQUE_MAX,
            Self::Gem => GEM_MAX,
        })
    }

    fn added_subheader(self) -> u32 {
        match self {
            Self::Gold => EXCHANGE_SUBHEADER_GC_GOLD_ADD,
            Self::Cheque => EXCHANGE_SUBHEADER_GC_CHEQUE_ADD,
            Self::Gem => EXCHANGE_SUBHEADER_GC_GEM_ADD,
        }
    }

    fn too_little_subheader(self) -> u32 {
        match self {
            Self::Gold => EXCHANGE_SUBHEADER_GC_LESS_GOLD,
            Self::Cheque => EXCHANGE_SUBHEADER_GC_LESS_CHEQUE,
            Self::Gem => EXCHANGE_SUBHEADER_GC_LESS_GEM,
        }
    }

    /// The other one cannot take that much. The gold line of the original is damaged in its source; this one is worded
    /// like the line for won.
    fn other_purse_full_line(self) -> &'static str {
        match self {
            Self::Gold => "You can't trade because the other character exceeds 2000000000 yang.",
            Self::Cheque => "You can't trade because the other character exceeds 999 won.",
            Self::Gem => "You can't trade because the other character exceeds 1000000 gaya.",
        }
    }

    /// Both read it when a purse turns out too full at the end (the original checked won and gaya only).
    fn limit_line(self) -> &'static str {
        match self {
            Self::Gold => "YANG LIMIT",
            Self::Cheque => "WON LIMIT",
            Self::Gem => "GAYA LIMIT",
        }
    }
}

/// An amount of every kind of money.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Money {
    pub gold: i64,
    pub cheque: i64,
    pub gem: i64,
}

impl Money {
    pub fn of(self, currency: Currency) -> i64 {
        match currency {
            Currency::Gold => self.gold,
            Currency::Cheque => self.cheque,
            Currency::Gem => self.gem,
        }
    }

    fn set(&mut self, currency: Currency, amount: i64) {
        match currency {
            Currency::Gold => self.gold = amount,
            Currency::Cheque => self.cheque = amount,
            Currency::Gem => self.gem = amount,
        }
    }

    pub fn is_none(self) -> bool {
        self == Self::default()
    }
}

/// What one side gives.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Offer {
    pub items: Vec<PlayerItem>,
    pub money: Money,
}

/// What the trade has to know about a player besides its offers.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Introduction {
    pub name: String,
    pub character_id: u32,
    pub purse: Money,
}

/// A deal both sides have accepted, as one of them sees it.
#[derive(Debug, Clone, PartialEq)]
pub struct Settlement {
    pub trade_id: u32,
    pub partner_vid: u32,
    pub partner: Introduction,
    pub giving: Offer,
    pub receiving: Offer,
}

/// Why a side cannot carry out the deal.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SideProblem {
    /// Something it offered is not there any more, or not as it was shown.
    OfferGone,
    /// It has no room for what it gets.
    NoRoom,
    /// Its purse cannot take the money.
    PurseFull(Currency),
}

impl SideProblem {
    /// The lines for the side that has the problem and for the other one.
    pub fn lines(self) -> (&'static str, &'static str) {
        match self {
            Self::OfferGone => ("[LS;897]", "[LS;898]"),
            Self::NoRoom => ("[LS;1130]", "[LS;899]"),
            Self::PurseFull(currency) => (currency.limit_line(), currency.limit_line()),
        }
    }
}

/// Whether a side can carry the deal out.
pub type SideAnswer = Result<(), SideProblem>;

/// Where the second connection says whether its side can carry the deal out. Dropped without an answer it says nothing,
/// which ends the trade.
#[derive(Debug, Clone)]
pub struct SettlementReply(Arc<Mutex<Option<oneshot::Sender<SideAnswer>>>>);

impl SettlementReply {
    pub fn new() -> (Self, oneshot::Receiver<SideAnswer>) {
        let (sender, answer) = oneshot::channel();
        (Self(Arc::new(Mutex::new(Some(sender)))), answer)
    }

    /// `false` when nobody waits for the answer any more: then the deal is off, whatever the answer was.
    pub fn answer(&self, answer: SideAnswer) -> bool {
        self.0.lock().expect("settlement reply poisoned").take().is_some_and(|sender| sender.send(answer).is_ok())
    }
}

impl PartialEq for SettlementReply {
    fn eq(&self, other: &Self) -> bool {
        Arc::ptr_eq(&self.0, &other.0)
    }
}

/// Why money was not laid on the table.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum MoneyRefusal {
    Silent,
    /// The packet that says the purse does not hold that much.
    TooLittle(Vec<u8>),
    /// A line for the chat window: the other one cannot take it.
    OtherPurseFull(&'static str),
}

/// What an acceptance led to.
#[derive(Debug, Clone, PartialEq)]
pub enum Acceptance {
    Nothing,
    /// Both are told; the other one has not accepted yet.
    Shown(Vec<Delivery>),
    /// Both have accepted: the deal is to be carried out.
    Settles(Box<Settlement>),
}

/// What a player who is asked for a trade is up to ([`crate::world::World::trade_candidate`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TradeCandidate {
    pub map_index: i32,
    pub x: i32,
    pub y: i32,
    pub is_dead: bool,
    /// It has a window open that rules a trade out.
    pub is_shopping: bool,
    pub block_mode: BlockMode,
}

/// Why no trade starts.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum StartRefusal {
    Silent,
    Line(&'static str),
    /// The packet that says the other one is trading already.
    Packet(Vec<u8>),
}

struct OfferedItem {
    item: PlayerItem,
    size: u8,
}

/// One side of a trade.
struct Side {
    vid: u32,
    introduction: Introduction,
    /// By the cell of the table its top lies in.
    items: BTreeMap<u8, OfferedItem>,
    money: Money,
    has_accepted: bool,
}

impl Side {
    fn new(vid: u32) -> Self {
        Self { vid, introduction: Introduction::default(), items: BTreeMap::new(), money: Money::default(), has_accepted: false }
    }

    fn offer(&self) -> Offer {
        Offer { items: self.items.values().map(|offered| offered.item.clone()).collect(), money: self.money }
    }

    /// Original `CGrid::IsEmpty`: the item stays on the table and on free cells.
    fn has_room(&self, cell: u8, size: u8) -> bool {
        let rows_of = |cell: u8, size: u8| (0..size).map(move |row| u16::from(cell) + u16::from(row) * u16::from(TABLE_COLUMNS));
        let covered: BTreeSet<u16> = self.items.iter().flat_map(|(cell, offered)| rows_of(*cell, offered.size)).collect();
        rows_of(cell, size).all(|wanted| wanted < u16::from(TABLE_COLUMNS * TABLE_ROWS) && !covered.contains(&wanted))
    }
}

/// The deal as `own` sees it.
fn settlement_between(trade_id: u32, own: &Side, other: &Side) -> Settlement {
    Settlement { trade_id, partner_vid: other.vid, partner: other.introduction.clone(), giving: own.offer(), receiving: other.offer() }
}

struct Trade {
    sides: [Side; 2],
    /// Both have accepted and the connections carry the deal out: nothing is changed any more.
    is_settling: bool,
}

impl Trade {
    /// The own side and the other one.
    fn sides_of(&mut self, vid: u32) -> (&mut Side, &mut Side) {
        let [first, second] = &mut self.sides;
        if first.vid == vid { (first, second) } else { (second, first) }
    }

    /// Whatever is changed on the table, both have to accept again.
    fn withdraw_acceptances(&mut self, vid: u32) -> Vec<Delivery> {
        let (own, other) = self.sides_of(vid);
        let (own_vid, other_vid) = (own.vid, other.vid);
        let mut deliveries = Vec::new();
        for (side, partner_vid) in [(own, other_vid), (other, own_vid)] {
            if std::mem::take(&mut side.has_accepted) {
                deliveries.extend(acceptance_shown(side.vid, partner_vid, false));
            }
        }
        deliveries
    }
}

/// Who trades with whom, and what lies between them. A lock around it is held for short stretches only.
#[derive(Default)]
pub struct TradeRegistry {
    trades: HashMap<u32, Trade>,
    trade_of: HashMap<u32, u32>,
    last_trade_id: u32,
}

impl TradeRegistry {
    fn trade_with(&mut self, vid: u32) -> Option<&mut Trade> {
        self.trades.get_mut(self.trade_of.get(&vid)?)
    }

    /// The trade of `vid` as long as its table may be changed: not any more once the other one has accepted (original
    /// `GetAcceptStatus`).
    fn open_table(&mut self, vid: u32) -> Option<&mut Trade> {
        self.trade_with(vid).filter(|trade| !trade.sides.iter().any(|side| side.vid != vid && side.has_accepted))
    }

    pub fn is_trading(&self, vid: u32) -> bool {
        self.trade_of.contains_key(&vid)
    }

    pub fn partner_of(&self, vid: u32) -> Option<u32> {
        self.trades.get(self.trade_of.get(&vid)?)?.sides.iter().map(|side| side.vid).find(|side_vid| *side_vid != vid)
    }

    /// Opens the window for both (original `ExchangeStart`).
    pub fn start(&mut self, asking_vid: u32, asked_vid: u32) -> Result<Vec<Delivery>, StartRefusal> {
        if asking_vid == asked_vid || self.is_trading(asking_vid) {
            return Err(StartRefusal::Silent);
        }
        if self.is_trading(asked_vid) {
            return Err(StartRefusal::Packet(TradePacket::new(EXCHANGE_SUBHEADER_GC_ALREADY).to_bytes()));
        }
        self.last_trade_id = self.last_trade_id.wrapping_add(1);
        self.trades.insert(self.last_trade_id, Trade { sides: [Side::new(asking_vid), Side::new(asked_vid)], is_settling: false });
        self.trade_of.extend([(asking_vid, self.last_trade_id), (asked_vid, self.last_trade_id)]);
        let start = |vid, partner_vid| Delivery { vid, packet: TradePacket { value: i64::from(partner_vid), ..TradePacket::new(EXCHANGE_SUBHEADER_GC_START) }.to_bytes() };
        Ok(vec![start(asked_vid, asking_vid), start(asking_vid, asked_vid)])
    }

    /// A side says who it is and what its purse holds now.
    pub fn introduce(&mut self, vid: u32, introduction: Introduction) {
        if let Some(trade) = self.trade_with(vid) {
            trade.sides_of(vid).0.introduction = introduction;
        }
    }

    /// The ids of the items `vid` has on the table.
    pub fn offered_by(&self, vid: u32) -> BTreeSet<u32> {
        let trade = self.trade_of.get(&vid).and_then(|trade_id| self.trades.get(trade_id));
        let side = trade.and_then(|trade| trade.sides.iter().find(|side| side.vid == vid));
        side.map(|side| side.items.values().map(|offered| offered.item.id).collect()).unwrap_or_default()
    }

    /// Original `CExchange::AddItem`: the item (`size` rows tall) is laid on the table with its top on `cell`.
    pub fn lay_item(&mut self, vid: u32, item: &PlayerItem, size: u8, cell: u8) -> Option<Vec<Delivery>> {
        let trade = self.open_table(vid)?;
        let (own, _) = trade.sides_of(vid);
        if own.items.values().any(|offered| offered.item.id == item.id) || !own.has_room(cell, size) {
            return None;
        }
        let mut deliveries = trade.withdraw_acceptances(vid);
        let (own, other) = trade.sides_of(vid);
        own.items.insert(cell, OfferedItem { item: item.clone(), size });
        deliveries.extend(shown_to_both(own.vid, other.vid, |is_own| TradePacket { is_own, value: i64::from(item.vnum), cell: table_cell(cell), item: Some(item), ..TradePacket::new(EXCHANGE_SUBHEADER_GC_ITEM_ADD) }));
        Some(deliveries)
    }

    /// Original `CExchange::RemoveItem`. The original named the item by the order it was laid down in, while the client
    /// empties the cell of that number; here it is the cell on the way in and out.
    pub fn take_item_back(&mut self, vid: u32, cell: u8) -> Option<Vec<Delivery>> {
        let trade = self.open_table(vid)?;
        let (own, other) = trade.sides_of(vid);
        own.items.remove(&cell)?;
        let mut deliveries = shown_to_both(own.vid, other.vid, |is_own| TradePacket { is_own, value: i64::from(cell), ..TradePacket::new(EXCHANGE_SUBHEADER_GC_ITEM_DEL) });
        deliveries.extend(trade.withdraw_acceptances(vid));
        Some(deliveries)
    }

    /// Original `CExchange::AddGold`, `AddCheque`, `AddGem`: an amount is laid down once and stays.
    pub fn lay_money(&mut self, vid: u32, currency: Currency, amount: i64) -> Result<Vec<Delivery>, MoneyRefusal> {
        let trade = self.trade_with(vid).ok_or(MoneyRefusal::Silent)?;
        let (own, other) = trade.sides_of(vid);
        if amount <= 0 {
            return Err(MoneyRefusal::Silent);
        }
        if other.introduction.purse.of(currency).saturating_add(amount) >= currency.limit() {
            return Err(MoneyRefusal::OtherPurseFull(currency.other_purse_full_line()));
        }
        if other.has_accepted {
            return Err(MoneyRefusal::Silent);
        }
        if own.introduction.purse.of(currency) < amount {
            return Err(MoneyRefusal::TooLittle(TradePacket::new(currency.too_little_subheader()).to_bytes()));
        }
        if own.money.of(currency) > 0 {
            return Err(MoneyRefusal::Silent);
        }
        let mut deliveries = trade.withdraw_acceptances(vid);
        let (own, other) = trade.sides_of(vid);
        own.money.set(currency, amount);
        deliveries.extend(shown_to_both(own.vid, other.vid, |is_own| TradePacket { is_own, value: amount, ..TradePacket::new(currency.added_subheader()) }));
        Ok(deliveries)
    }

    /// Original `CExchange::Accept(true)`.
    pub fn accept(&mut self, vid: u32) -> Acceptance {
        let Some(&trade_id) = self.trade_of.get(&vid) else { return Acceptance::Nothing };
        let Some(trade) = self.trades.get_mut(&trade_id).filter(|trade| !trade.is_settling) else { return Acceptance::Nothing };
        let (own, other) = trade.sides_of(vid);
        if std::mem::replace(&mut own.has_accepted, true) {
            return Acceptance::Nothing;
        }
        if !other.has_accepted {
            return Acceptance::Shown(acceptance_shown(own.vid, other.vid, true));
        }
        let settlement = settlement_between(trade_id, own, other);
        trade.is_settling = true;
        Acceptance::Settles(Box::new(settlement))
    }

    /// The deal of this trade as `vid` sees it, while it is being carried out.
    pub fn settlement_for(&mut self, vid: u32, trade_id: u32) -> Option<Settlement> {
        let trade = self.trades.get_mut(&trade_id).filter(|trade| trade.is_settling && trade.sides.iter().any(|side| side.vid == vid))?;
        let (own, other) = trade.sides_of(vid);
        Some(settlement_between(trade_id, own, other))
    }

    /// The trade is over, done or not (original `CExchange::Cancel`): both windows close.
    pub fn end(&mut self, vid: u32) -> Vec<Delivery> {
        let Some(trade) = self.trade_of.get(&vid).and_then(|trade_id| self.trades.remove(trade_id)) else { return Vec::new() };
        self.trade_of.retain(|side_vid, _| trade.sides.iter().all(|side| side.vid != *side_vid));
        trade.sides.iter().map(|side| Delivery { vid: side.vid, packet: TradePacket::new(EXCHANGE_SUBHEADER_GC_END).to_bytes() }).collect()
    }
}

/// Whether somebody at `position` with a purse of `gold` may ask `candidate` for a trade; the lines and their order are
/// the original's (`CInputMain::Exchange`, `ExchangeStart`).
pub fn check_start(gold: i64, is_shopping: bool, map_index: i32, position: (i32, i32), candidate: &TradeCandidate) -> Result<(), StartRefusal> {
    if candidate.is_dead {
        return Err(StartRefusal::Silent);
    }
    if gold >= Currency::Gold.limit() {
        return Err(StartRefusal::Line(OWN_PURSE_FULL_LINE));
    }
    if is_shopping {
        return Err(StartRefusal::Line(OWN_WINDOW_OPEN_LINE));
    }
    if candidate.is_shopping {
        return Err(StartRefusal::Line(OTHER_WINDOW_OPEN_LINE));
    }
    if is_out_of_reach(map_index, position, candidate) { Err(StartRefusal::Silent) } else { Ok(()) }
}

/// Whether two players are too far apart to trade.
pub fn is_out_of_reach(map_index: i32, position: (i32, i32), other: &TradeCandidate) -> bool {
    map_index != other.map_index || approximate_distance(position.0 - other.x, position.1 - other.y) >= TRADE_DISTANCE_UNITS
}

/// The item a player wants to lay on the table and its height; why not otherwise (with a line, if there is one).
pub fn item_to_offer(inventory: &Inventory, cell: &ItemPos, tables: &BootTables) -> Result<(PlayerItem, u8), Option<&'static str>> {
    // Worn items are not offered (original `IsEquipPosition`).
    let slot = inventory::slot_of_client_cell(cell).filter(|slot| slot.0 != WINDOW_EQUIPMENT).ok_or(None)?;
    let item = inventory.get(slot).ok_or(None)?;
    let proto = tables.item(item.vnum).ok_or(None)?;
    if proto.anti_flags & ITEM_ANTIFLAG_GIVE != 0 {
        return Err(Some(NOT_TO_GIVE_LINE));
    }
    Ok((item.clone(), proto.size.max(1)))
}

/// Whether the character can do its side of the deal (original `Check`, `CheckSpace`): what it gives is there as it was
/// shown, what it gets fits. The answer is where the received items go. What it gives away makes no room, as in the
/// original.
pub fn check_side(character: &PlayerCharacter, giving: &Offer, receiving: &Offer, tables: &BootTables) -> Result<Vec<Slot>, SideProblem> {
    let purse = character.purse();
    let has_items = giving.items.iter().all(|item| character.inventory.get((item.window, item.pos)) == Some(item));
    if !has_items || Currency::ALL.into_iter().any(|currency| purse.of(currency) < giving.money.of(currency)) {
        return Err(SideProblem::OfferGone);
    }
    if let Some(currency) = Currency::ALL.into_iter().find(|currency| receiving.money.of(*currency) > 0 && purse.of(*currency) + receiving.money.of(*currency) >= currency.limit()) {
        return Err(SideProblem::PurseFull(currency));
    }
    let mut filled = character.inventory.clone();
    let mut places = Vec::new();
    for item in &receiving.items {
        let place = tables.item(item.vnum).and_then(|proto| filled.first_free_place_for(proto, item.vnum, Some(tables))).ok_or(SideProblem::NoRoom)?;
        filled.put(PlayerItem { window: place.0, pos: place.1, ..item.clone() });
        places.push(place);
    }
    Ok(places)
}

/// Does the character's side of the deal (original `Done`), after [`check_side`] said where the items go. The items keep
/// their ids: only the owner changes, so the stored row moves from one to the other in one piece.
pub fn carry_out(character: &mut PlayerCharacter, giving: &Offer, receiving: &Offer, places: &[Slot], tables: &BootTables) -> ItemChange {
    let mut change = ItemChange::default();
    for item in &giving.items {
        let slot = (item.window, item.pos);
        character.inventory.take(slot);
        change.packets.push(inventory::item_delete_packet(slot).to_wire_bytes());
    }
    for (item, (window, pos)) in receiving.items.iter().zip(places) {
        let item = PlayerItem { window: *window, pos: *pos, owner: character.player_id(), ..item.clone() };
        change.packets.push(inventory::new_item_set_packet(&item, Some(tables)).to_wire_bytes());
        character.inventory.put(item.clone());
        change.saves.push(item);
    }
    if !giving.money.is_none() || !receiving.money.is_none() {
        character.exchange_money(giving.money, receiving.money);
        change.packets.push(character.points_packet().to_wire_bytes());
    }
    change
}

/// The line both read after the deal, with the name of the other one.
pub fn success_line(partner_name: &str) -> String {
    format!("[LS;900;{partner_name}]")
}

/// `GC_EXCHANGE` (original `exchange_packet`).
struct TradePacket<'a> {
    subheader: u32,
    is_own: bool,
    /// `arg1`: a vid, a vnum, a cell, an amount or a yes / no.
    value: i64,
    cell: ItemPos,
    item: Option<&'a PlayerItem>,
}

/// The table is no window of its own for the client (original `TItemPos(RESERVED_WINDOW, ...)`).
fn table_cell(cell: u8) -> ItemPos {
    ItemPos { window_type: RESERVED_WINDOW as u8, cell: u16::from(cell) }
}

impl TradePacket<'_> {
    fn new(subheader: u32) -> Self {
        Self { subheader, is_own: false, value: 0, cell: table_cell(0), item: None }
    }

    fn to_bytes(&self) -> Vec<u8> {
        let fixed = Exchange { header: game_to_client::EXCHANGE, sub_header: self.subheader as u8, is_me: u8::from(self.is_own), arg1: self.value, arg2: self.cell.clone(), arg4: table_cell(0), ..Exchange::default() };
        match self.item {
            // The place in the inventory lets the client grey the item out there.
            Some(item) => Exchange { arg3: item.count, arg4: inventory::client_cell((item.window, item.pos)), sockets: item.sockets, attr: item.attr.clone(), look: item.look, ..fixed },
            None => fixed,
        }
        .to_wire_bytes()
    }
}

/// One packet for the side that did something and one for the other.
fn shown_to_both<'a>(own_vid: u32, other_vid: u32, packet: impl Fn(bool) -> TradePacket<'a>) -> Vec<Delivery> {
    vec![Delivery { vid: own_vid, packet: packet(true).to_bytes() }, Delivery { vid: other_vid, packet: packet(false).to_bytes() }]
}

fn acceptance_shown(vid: u32, partner_vid: u32, has_accepted: bool) -> Vec<Delivery> {
    shown_to_both(vid, partner_vid, |is_own| TradePacket { is_own, value: i64::from(has_accepted), ..TradePacket::new(EXCHANGE_SUBHEADER_GC_ACCEPT) })
}

#[cfg(test)]
#[path = "../../../tests/unit/game/trade.rs"]
mod tests;
