//! The storages of an account: the safebox and the mall, where bought items wait (original `safebox.cpp`,
//! `CHARACTER::ReqSafeboxLoad` / `LoadSafebox` / `LoadMall`, `CInputMain::SafeboxCheckin` / `SafeboxCheckout`).
//!
//! Both are a grid of five columns that every character of the account shares. The items lie at the db service and
//! come when a storage is opened; every change is stored at once, so closing a storage only forgets it.
//! [`StorageDoor`] decides when a storage may be opened, [`Storage`] is an open one.
//!
//! Deliberate differences from the original:
//! - Putting a part of a stack onto another one leaves the rest where it was (the original took the rest out of the
//!   grid as well, and it was gone until the next opening).
//! - A negative number of items to move is refused (the original counted it backwards and made items out of nothing).
//! - An item may be moved onto cells it covers itself (one row down), as in the inventory.
//! - The stones of the mall get their bonuses when they are taken out, not already when that is refused.

use std::collections::BTreeMap;

use hyunasf_protocol::generated::constants::{ITEM_ANTIFLAG_SAFEBOX, ITEM_ANTIFLAG_STACK, ITEM_FLAG_IRREMOVABLE, ITEM_FLAG_STACKABLE, MALL, SAFEBOX};
use hyunasf_protocol::generated::client_to_game::SafeboxSize;
use hyunasf_protocol::generated::game_to_client::ItemSet;
use hyunasf_protocol::generated::headers::game_to_client;
use hyunasf_protocol::generated::tables::{ItemPos, PlayerItem, SafeboxTable};
use hyunasf_protocol::wire::{FixedCString, WireCodec, WireError};
use tokio::time::Instant;
use tracing::warn;

use crate::boot_tables::BootTables;
use crate::dragon_soul;
use crate::inventory::{self, Inventory, ItemChange, Slot, WINDOW_DRAGON_SOUL, WINDOW_INVENTORY};
use crate::player_character::STACK_LIMIT;
use crate::special_inventory;

const COLUMNS: u16 = 5;
/// Rows of one page (original `SAFEBOX_PAGE_SIZE`).
const PAGE_ROWS: u8 = 9;
/// Pages of the mall, and of the safebox of somebody who has the larger one.
const LARGE_PAGES: u8 = 3;
/// Longest password (original `SAFEBOX_PASSWORD_MAX_LEN`).
pub const PASSWORD_MAX_LENGTH: usize = 6;
/// The password of an account that never chose one.
const DEFAULT_PASSWORD: &str = "000000";
/// How long a storage stays shut after it was asked for or closed.
const REOPENING_DELAY: std::time::Duration = std::time::Duration::from_secs(10);
/// The db service answers a request long before this, unless its database failed: then it does not answer at all.
const ANSWER_PATIENCE: std::time::Duration = REOPENING_DELAY;
/// The unique items that make the safebox larger (original `UNIQUE_GROUP_LARGE_SAFEBOX`, group 10021 of
/// `special_item_group.txt`).
pub const LARGE_SAFEBOX_ITEM_VNUMS: [u32; 3] = [72_019, 72_020, 72_021];
/// The scroll that makes the safebox larger may not lie in it (original `UNIQUE_ITEM_SAFEBOX_EXPAND`).
const SAFEBOX_EXPANSION_VNUM: u32 = 71_009;

/// "Wrong password."
pub const WRONG_PASSWORD_LINE: &str = "[LS;526]";
const ALREADY_OPEN_LINE: &str = "[LS;527]";
const TOO_SOON_LINE: &str = "[LS;528]";
/// "It cannot be put there."
const NO_PLACE_LINE: &str = "[LS;666]";
/// "This item cannot be stored."
pub const NOT_TO_STORE_LINE: &str = "[LS;667]";
/// A shop or a trade is open.
pub const OTHER_WINDOW_OPEN_LINE: &str = "[LS;773]";
pub const PASSWORD_CHANGED_LINE: &str = "[LS;774]";
pub const PASSWORD_NOT_CHANGED_LINE: &str = "[LS;775]";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StorageKind {
    Safebox,
    Mall,
}

impl StorageKind {
    fn window(self) -> u8 {
        (match self {
            Self::Safebox => SAFEBOX,
            Self::Mall => MALL,
        }) as u8
    }

    /// The command that makes the client ask for the password.
    pub fn password_prompt(self) -> &'static str {
        match self {
            Self::Safebox => "ShowMeSafeboxPassword",
            Self::Mall => "ShowMeMallPassword",
        }
    }

    /// The command that closes the window of the client.
    pub fn closing_command(self) -> &'static str {
        match self {
            Self::Safebox => "CloseSafebox",
            Self::Mall => "CloseMall",
        }
    }

    fn opening_header(self) -> u8 {
        match self {
            Self::Safebox => game_to_client::SAFEBOX_SIZE,
            Self::Mall => game_to_client::MALL_OPEN,
        }
    }

    fn set_header(self) -> u8 {
        match self {
            Self::Safebox => game_to_client::SAFEBOX_SET,
            Self::Mall => game_to_client::MALL_SET,
        }
    }

    fn delete_header(self) -> u8 {
        match self {
            Self::Safebox => game_to_client::SAFEBOX_DEL,
            Self::Mall => game_to_client::MALL_DEL,
        }
    }
}

/// What a player wants of a storage (the chat commands of the windows).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum StorageRequest {
    /// Open it; the player is asked for the password only when there is one.
    Open(StorageKind),
    /// Ask the player for the password.
    AskPassword(StorageKind),
    EnterPassword(StorageKind, String),
    Close(StorageKind),
    ChangePassword { old: String, new: String },
}

/// The bytes of a password that may be one: not empty, not too long.
pub fn checked_password(text: &str) -> Option<FixedCString<7>> {
    (1..=PASSWORD_MAX_LENGTH).contains(&text.len()).then(|| FixedCString::from_text(text))
}

/// Why a storage is not opened; `Silent` when nothing is said.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OpeningRefusal {
    Silent,
    Line(&'static str),
}

/// What happens after a request to open a storage without a password.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Knock {
    /// The db service is asked with this password.
    Ask(FixedCString<7>),
    /// The account has a password: the player has to enter it.
    PasswordNeeded,
}

#[derive(Debug, Clone, Copy)]
struct Attempt {
    kind: StorageKind,
    /// Nobody typed a password: the default one was tried.
    is_knock: bool,
    asked_at: Instant,
}

/// Decides when the storages may be opened. One request is on its way to the db service at a time, because its answer to
/// a wrong password does not say which storage was meant.
///
/// The original read at the login, straight from the database, whether the account has a password. This service has no
/// database: it finds out by trying the default password when the player opens a storage without one.
#[derive(Debug, Default)]
pub struct StorageDoor {
    attempt: Option<Attempt>,
    safebox_used_at: Option<Instant>,
    mall_used_at: Option<Instant>,
    has_password: bool,
}

impl StorageDoor {
    fn used_at(&mut self, kind: StorageKind) -> &mut Option<Instant> {
        match kind {
            StorageKind::Safebox => &mut self.safebox_used_at,
            StorageKind::Mall => &mut self.mall_used_at,
        }
    }

    /// The player opens a storage without having typed a password.
    pub fn knock(&mut self, kind: StorageKind, is_open: bool, now: Instant) -> Result<Knock, OpeningRefusal> {
        if self.has_password {
            return Ok(Knock::PasswordNeeded);
        }
        self.begin(kind, DEFAULT_PASSWORD, true, is_open, now).map(Knock::Ask)
    }

    /// The player typed a password: what the db service is asked with.
    pub fn enter(&mut self, kind: StorageKind, password: &str, is_open: bool, now: Instant) -> Result<FixedCString<7>, OpeningRefusal> {
        self.begin(kind, password, false, is_open, now)
    }

    fn begin(&mut self, kind: StorageKind, password: &str, is_knock: bool, is_open: bool, now: Instant) -> Result<FixedCString<7>, OpeningRefusal> {
        let password = checked_password(password).ok_or(OpeningRefusal::Line(WRONG_PASSWORD_LINE))?;
        if is_open {
            return Err(OpeningRefusal::Line(ALREADY_OPEN_LINE));
        }
        if self.used_at(kind).is_some_and(|used_at| now.duration_since(used_at) < REOPENING_DELAY) {
            return Err(OpeningRefusal::Line(TOO_SOON_LINE));
        }
        if self.attempt.is_some_and(|attempt| now.duration_since(attempt.asked_at) < ANSWER_PATIENCE) {
            return Err(OpeningRefusal::Silent);
        }
        *self.used_at(kind) = Some(now);
        self.attempt = Some(Attempt { kind, is_knock, asked_at: now });
        Ok(password)
    }

    /// The items of a storage arrived; false when nobody waits for them (any more).
    pub fn accept(&mut self, kind: StorageKind) -> bool {
        self.attempt.take_if(|attempt| attempt.kind == kind).is_some()
    }

    /// The password was wrong. When nobody typed one, the account has a password: the storage to ask it for is returned,
    /// and the player may enter it at once.
    pub fn reject(&mut self) -> Option<StorageKind> {
        let attempt = self.attempt.take().filter(|attempt| attempt.is_knock)?;
        self.has_password = true;
        *self.used_at(attempt.kind) = None;
        Some(attempt.kind)
    }

    pub fn password_was_changed(&mut self) {
        self.has_password = true;
    }

    pub fn closed(&mut self, kind: StorageKind, now: Instant) {
        *self.used_at(kind) = Some(now);
    }

    /// The character leaves the game: an answer that is still on its way is for nobody.
    pub fn forget_attempt(&mut self) {
        self.attempt = None;
    }
}

/// Decodes `DG_SAFEBOX_LOAD` / `DG_MALL_LOAD`: the header row, then its items.
pub fn decode_load(payload: &[u8]) -> Result<(SafeboxTable, Vec<PlayerItem>), WireError> {
    let mut input = payload;
    let table = SafeboxTable::decode(&mut input)?;
    let items = (0..table.item_count).map(|_| PlayerItem::decode(&mut input)).collect::<Result<_, _>>()?;
    Ok((table, items))
}

/// An open storage.
#[derive(Debug)]
pub struct Storage {
    kind: StorageKind,
    account_id: u32,
    rows: u8,
    items: BTreeMap<u16, PlayerItem>,
}

impl Storage {
    /// `is_large` counts for the safebox only: the size the database keeps does not (the original ignores it as well).
    /// Items that lie outside (of a safebox that was larger once), on others or that the item table does not know stay at
    /// the db service and are not shown.
    pub fn new(kind: StorageKind, account_id: u32, is_large: bool, delivered: Vec<PlayerItem>, tables: Option<&BootTables>) -> Self {
        let pages = if is_large || kind == StorageKind::Mall { LARGE_PAGES } else { 1 };
        let mut storage = Self { kind, account_id, rows: pages * PAGE_ROWS, items: BTreeMap::new() };
        for item in delivered {
            let is_known = tables.is_some_and(|tables| tables.item(item.vnum).is_some());
            if is_known && storage.fits(item.pos, inventory::item_size(&item, tables), tables) {
                storage.items.insert(item.pos, item);
            } else {
                warn!(id = item.id, vnum = item.vnum, position = item.pos, ?kind, "an item of a storage has no place in it");
            }
        }
        storage
    }

    /// The window opens with its size (in rows), then every item appears.
    pub fn opening_packets(&self, tables: Option<&BootTables>) -> Vec<Vec<u8>> {
        let size = SafeboxSize { header: self.kind.opening_header(), size: self.rows }.to_wire_bytes();
        std::iter::once(size).chain(self.items.values().map(|item| self.set_packet(item, tables))).collect()
    }

    pub fn get(&self, position: u8) -> Option<&PlayerItem> {
        self.items.get(&u16::from(position))
    }

    fn set_packet(&self, item: &PlayerItem, tables: Option<&BootTables>) -> Vec<u8> {
        ItemSet { header: self.kind.set_header(), cell: ItemPos { window_type: self.kind.window(), cell: item.pos }, ..inventory::item_set_packet(item, tables) }.to_wire_bytes()
    }

    /// Original `TPacketGCItemDel`: the header and the cell.
    fn delete_packet(&self, position: u16) -> Vec<u8> {
        // No storage has more than 135 cells.
        vec![self.kind.delete_header(), position as u8]
    }

    /// Whether an item of `size` rows fits with its top cell at `position`. The pages are only how the window shows the
    /// grid: an item may reach from one into the next, like in the original.
    fn fits(&self, position: u16, size: u8, tables: Option<&BootTables>) -> bool {
        let is_covered = |cell: u16| self.items.values().any(|item| (0..u16::from(inventory::item_size(item, tables))).any(|row| item.pos + row * COLUMNS == cell));
        (0..u16::from(size)).map(|row| position.saturating_add(row * COLUMNS)).all(|cell| cell < u16::from(self.rows) * COLUMNS && !is_covered(cell))
    }

    /// Whether the item of the character may be laid at `position`; the reasons and their order are the original's
    /// (`SafeboxCheckin`). `is_carried` is false for a worn item.
    pub fn check_deposit(&self, item: &PlayerItem, position: u8, is_carried: bool, tables: &BootTables) -> Result<(), Option<&'static str>> {
        let proto = tables.item(item.vnum).ok_or(None)?;
        if !is_carried && proto.flags & ITEM_FLAG_IRREMOVABLE != 0 {
            return Err(Some(NOT_TO_STORE_LINE));
        }
        if !self.fits(u16::from(position), proto.size.max(1), Some(tables)) {
            return Err(Some(NO_PLACE_LINE));
        }
        if item.vnum == SAFEBOX_EXPANSION_VNUM || proto.anti_flags & ITEM_ANTIFLAG_SAFEBOX != 0 {
            return Err(Some(NOT_TO_STORE_LINE));
        }
        Ok(())
    }

    /// Lays an item on a cell that is known to be free. It belongs to the account from now on.
    pub fn put(&mut self, mut item: PlayerItem, position: u8, tables: Option<&BootTables>) -> ItemChange {
        (item.window, item.pos, item.owner) = (self.kind.window(), u16::from(position), self.account_id);
        let change = ItemChange { packets: vec![self.set_packet(&item, tables)], saves: vec![item.clone()], ..ItemChange::default() };
        self.items.insert(item.pos, item);
        change
    }

    /// Takes the item at `position` out, with the packet that says so.
    pub fn take(&mut self, position: u8) -> Option<(PlayerItem, Vec<u8>)> {
        let item = self.items.remove(&u16::from(position))?;
        let packet = self.delete_packet(item.pos);
        Some((item, packet))
    }

    /// Original `CSafebox::MoveItem`: a stack goes onto one of its kind as far as that has room (`count` of it, all for
    /// zero), anything else moves to a free place as a whole. What cannot be done is not answered.
    pub fn move_item(&mut self, from: u16, to: u16, count: i16, tables: &BootTables) -> ItemChange {
        let mut change = ItemChange::default();
        let (Some(moved), Ok(count)) = (self.items.get(&from).cloned(), u32::try_from(count)) else { return change };
        if from == to || moved.count < count {
            return change;
        }
        let is_stackable = tables.item(moved.vnum).is_some_and(|proto| proto.flags & ITEM_FLAG_STACKABLE != 0 && proto.anti_flags & ITEM_ANTIFLAG_STACK == 0);
        if let Some(onto) = self.items.get(&to).filter(|onto| is_stackable && onto.vnum == moved.vnum).cloned() {
            let wanted = if count == 0 { moved.count } else { count };
            let amount = wanted.min(STACK_LIMIT.saturating_sub(onto.count));
            if onto.sockets == moved.sockets && amount > 0 {
                self.pour(moved, onto, amount, tables, &mut change);
            }
            return change;
        }
        // Its own cells do not stand in its way.
        self.items.remove(&from);
        if !self.fits(to, inventory::item_size(&moved, Some(tables)), Some(tables)) {
            self.items.insert(from, moved);
            return change;
        }
        change.packets.push(self.delete_packet(from));
        self.lay(PlayerItem { pos: to, ..moved }, tables, &mut change);
        change
    }

    fn pour(&mut self, mut moved: PlayerItem, mut onto: PlayerItem, amount: u32, tables: &BootTables, change: &mut ItemChange) {
        moved.count -= amount;
        onto.count += amount;
        if moved.count == 0 {
            self.items.remove(&moved.pos);
            change.packets.push(self.delete_packet(moved.pos));
            change.destroys.push(moved.id);
        } else {
            self.lay(moved, tables, change);
        }
        self.lay(onto, tables, change);
    }

    fn lay(&mut self, item: PlayerItem, tables: &BootTables, change: &mut ItemChange) {
        change.packets.push(self.set_packet(&item, Some(tables)));
        change.saves.push(item.clone());
        self.items.insert(item.pos, item);
    }
}

/// A stone of the mall is new: it gets its bonuses and its time when it is taken out. Everything else is what it was.
pub fn unwrap_item(kind: StorageKind, item: &mut PlayerItem, tables: &BootTables, random: &mut fastrand::Rng) {
    if let Some(proto) = tables.item(item.vnum).filter(|proto| kind == StorageKind::Mall && dragon_soul::is_stone(proto)) {
        dragon_soul::initialize(item, proto, &tables.dragon_soul, random);
    }
}

/// Where an item taken out of a storage goes when the player wants it at `wanted`; the reasons are the original's
/// (`SafeboxCheckout`). A stone that is laid on the wrong box of the stone inventory finds its own.
pub fn place_for_withdrawal(inventory: &Inventory, item: &PlayerItem, wanted: &ItemPos, tables: &BootTables) -> Result<Slot, Option<&'static str>> {
    let proto = tables.item(item.vnum).ok_or(None)?;
    let slot = inventory::slot_of_client_cell(wanted).ok_or(None)?;
    if dragon_soul::is_stone(proto) {
        if slot.0 != WINDOW_DRAGON_SOUL {
            return Err(Some(NO_PLACE_LINE));
        }
        if inventory.get(slot).is_some() {
            return Err(None);
        }
        if dragon_soul::box_cells(proto, item.vnum).is_some_and(|cells| cells.contains(&slot.1)) {
            return Ok(slot);
        }
        return inventory.first_free_stone_cell(proto, item.vnum).map(|cell| (WINDOW_DRAGON_SOUL, cell)).ok_or(Some(NO_PLACE_LINE));
    }
    match slot.0 {
        WINDOW_DRAGON_SOUL => Err(Some(NO_PLACE_LINE)),
        // A special page takes only the items of its kind.
        WINDOW_INVENTORY if special_inventory::cell_takes(slot.1, Some(proto)) && inventory.fits(slot.1, proto.size.max(1), &[], Some(tables)) => Ok(slot),
        _ => Err(None),
    }
}

#[cfg(test)]
#[path = "../../../tests/unit/game/safebox.rs"]
mod tests;
