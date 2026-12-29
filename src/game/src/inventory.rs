//! The items a character carries: loading them from the db service and describing them to the client
//! (original `CInputDB::ItemLoad`, `CItem::AddToCharacter`, `packet_item_set`).

use std::collections::{BTreeMap, BTreeSet, HashSet};

use bytes::Buf;
use hyunasf_protocol::carried_cells::{WORN_CELLS, is_carried_cell};
use hyunasf_protocol::generated::constants::{DRAGON_SOUL_INVENTORY, DRAGON_SOUL_INVENTORY_MAX_NUM};
use hyunasf_protocol::generated::game_to_client::{ItemDelDeprecated, ItemSet};
use hyunasf_protocol::generated::headers::game_to_client;
use hyunasf_protocol::generated::tables::{ItemPos, ItemTable, PlayerItem};
use hyunasf_protocol::wire::{WireCodec, WireError};
use tracing::warn;

use crate::boot_tables::BootTables;
use crate::dragon_soul;
use crate::item_apply_random::RandomApplies;
use crate::special_inventory::SpecialInventoryKind;

/// Window numbers of the item windows (original `EWindows`).
pub const WINDOW_INVENTORY: u8 = 1;
pub const WINDOW_EQUIPMENT: u8 = 2;
/// The inventory of the dragon soul stones ([`crate::dragon_soul`]).
pub const WINDOW_DRAGON_SOUL: u8 = DRAGON_SOUL_INVENTORY as u8;

/// Cells of the original's carried inventory (`INVENTORY_MAX_NUM`, its extension pages included). The worn cells follow
/// them in the client's window, and the costume pages those ([`hyunasf_protocol::carried_cells`]).
pub const INVENTORY_CELL_COUNT: u16 = 1080;

/// The carried cells form pages of 5 columns and 9 rows (original `INVENTORY_PAGE_COLUMN` / `_SIZE`); an item
/// two cells tall also takes the cell under its own, and never reaches into the next page.
pub const INVENTORY_COLUMNS: u16 = 5;
pub const INVENTORY_PAGE_SIZE: u16 = 45;
/// The pages every item may go to; the pages after them are the special pages (books, stones, ...), each kind
/// of which takes only its own items ([`crate::special_inventory`]; original `INVENTORY_NORMAL_MAX_NUM`).
pub const NORMAL_CELL_COUNT: u16 = 180;

/// Where an item lies: a window and a cell in it.
pub type Slot = (u8, u16);

#[derive(Debug, Clone, Default)]
pub struct Inventory {
    items: BTreeMap<Slot, PlayerItem>,
    /// The ids of the items that lie on the table of a trade ([`crate::trade`]): nothing else is done with them
    /// meanwhile (original `IsExchanging`).
    offered: BTreeSet<u32>,
    /// The db service delivers the items once per character (original `IsItemLoaded`).
    loaded: bool,
}

impl Inventory {
    /// Decodes the payload of `DG_ITEM_LOAD`: `u32 count | count items`.
    pub fn decode_payload(payload: &[u8]) -> Result<Vec<PlayerItem>, WireError> {
        let mut input = payload;
        if input.remaining() < 4 {
            return Err(WireError::InsufficientBytes { needed: 4, available: input.remaining() });
        }
        let count = input.get_u32_le() as usize;
        // A count the payload cannot hold is a malformed packet, not a reason to allocate.
        if count > input.remaining() / <PlayerItem as WireCodec>::WIRE_SIZE {
            return Err(WireError::InsufficientBytes { needed: count * <PlayerItem as WireCodec>::WIRE_SIZE, available: input.remaining() });
        }
        (0..count).map(|_| PlayerItem::decode(&mut input)).collect()
    }

    /// Takes the items the db service delivered. Items that stand where another item already is go to the first free
    /// place of the inventory that fits them, and items the item table does not know are dropped (like the original).
    pub fn load(&mut self, delivered: Vec<PlayerItem>, tables: Option<&BootTables>) {
        self.loaded = true;
        let mut displaced = Vec::new();
        for item in delivered {
            if tables.is_some_and(|tables| tables.item(item.vnum).is_none()) {
                warn!(vnum = item.vnum, id = item.id, "an item the item table does not know is left out");
                continue;
            }
            // Stones have an inventory of their own; one that lies among the other items moves there.
            let is_stray_stone = item.window == WINDOW_INVENTORY && tables.and_then(|tables| tables.item(item.vnum)).is_some_and(dragon_soul::is_stone);
            let free = if is_stray_stone {
                false
            } else if item.window == WINDOW_INVENTORY {
                self.fits(item.pos, item_size(&item, tables), &[], tables)
            } else {
                !self.items.contains_key(&(item.window, item.pos))
            };
            if free {
                self.put(item);
            } else {
                displaced.push(item);
            }
        }
        for mut item in displaced {
            // Like a new arrival, it goes to the pages of its kind.
            let free_place = match tables.and_then(|tables| tables.item(item.vnum)) {
                Some(proto) => self.first_free_place_for(proto, item.vnum, tables),
                None => self.first_free_cell(item_size(&item, tables), &[], tables).map(|cell| (WINDOW_INVENTORY, cell)),
            };
            match free_place {
                Some(place) => {
                    (item.window, item.pos) = place;
                    self.put(item);
                }
                None => warn!(id = item.id, "no room left for a displaced item"),
            }
        }
    }

    /// The carried cells that items cover, leaving out the items with the given ids.
    fn covered_cells(&self, ignoring: &[u32], tables: Option<&BootTables>) -> HashSet<u16> {
        self.items
            .values()
            .filter(|item| item.window == WINDOW_INVENTORY && !ignoring.contains(&item.id))
            .flat_map(|item| (0..u16::from(item_size(item, tables))).map(|row| item.pos + row * INVENTORY_COLUMNS))
            .collect()
    }

    /// Does an item of `size` rows fit with its top cell at `base`? It must stay on its page and on free cells.
    pub fn fits(&self, base: u16, size: u8, ignoring: &[u32], tables: Option<&BootTables>) -> bool {
        let covered = self.covered_cells(ignoring, tables);
        (0..u16::from(size.max(1))).map(|row| base + row * INVENTORY_COLUMNS).all(|cell| {
            is_carried_cell(cell) && cell / INVENTORY_PAGE_SIZE == base / INVENTORY_PAGE_SIZE && !covered.contains(&cell)
        })
    }

    /// The first top cell of the normal pages where an item of `size` rows fits (original `GetEmptyInventory`
    /// for an item that is of no special kind).
    pub fn first_free_cell(&self, size: u8, ignoring: &[u32], tables: Option<&BootTables>) -> Option<u16> {
        (0..NORMAL_CELL_COUNT).find(|cell| self.fits(*cell, size, ignoring, tables))
    }

    /// The first top cell where a newly arrived item like `proto` goes (original `GetEmptyInventory`): a book,
    /// a stone, an upgrade item, a chest, a bonus changer or a costume onto the special pages of its kind, and nowhere else
    /// when those are full (the original is built without `ENABLE_CAN_RECEIVE_INVITEM_`); everything else onto
    /// the normal pages.
    pub fn first_free_cell_for(&self, proto: &ItemTable, tables: Option<&BootTables>) -> Option<u16> {
        let size = proto.size.max(1);
        match SpecialInventoryKind::of_item(proto) {
            Some(kind) => kind.cells().find(|cell| self.fits(*cell, size, &[], tables)),
            None => self.first_free_cell(size, &[], tables),
        }
    }

    /// The first free cell of a stone's box in the stone inventory (original `GetEmptyDragonSoulInventory`).
    pub fn first_free_stone_cell(&self, proto: &ItemTable, vnum: u32) -> Option<u16> {
        dragon_soul::box_cells(proto, vnum)?.find(|cell| !self.items.contains_key(&(WINDOW_DRAGON_SOUL, *cell)))
    }

    /// Where a newly arrived item goes: a dragon soul stone into its box, everything else into the carried inventory
    /// ([`Self::first_free_cell_for`]).
    pub fn first_free_place_for(&self, proto: &ItemTable, vnum: u32, tables: Option<&BootTables>) -> Option<Slot> {
        if dragon_soul::is_stone(proto) {
            return self.first_free_stone_cell(proto, vnum).map(|cell| (WINDOW_DRAGON_SOUL, cell));
        }
        self.first_free_cell_for(proto, tables).map(|cell| (WINDOW_INVENTORY, cell))
    }

    /// The items of one window, by cell.
    pub fn items_of_window(&self, window: u8) -> impl Iterator<Item = &PlayerItem> {
        self.items.range((window, 0)..=(window, u16::MAX)).map(|(_, item)| item)
    }

    /// Every item the character has, carried or worn.
    pub fn items(&self) -> impl Iterator<Item = &PlayerItem> {
        self.items.values()
    }

    /// Where the item with this id is (carried or worn).
    pub fn slot_of_id(&self, item_id: u32) -> Option<Slot> {
        self.items.iter().find(|(_, item)| item.id == item_id).map(|(slot, _)| *slot)
    }

    /// The carried item whose top cell is `cell`.
    pub fn item_at_top_cell(&self, cell: u16) -> Option<&PlayerItem> {
        self.items.get(&(WINDOW_INVENTORY, cell))
    }

    /// The items with these ids lie on the table of a trade now, and no others.
    pub fn set_offered(&mut self, item_ids: BTreeSet<u32>) {
        self.offered = item_ids;
    }

    /// Whether the item lies on the table of a trade.
    pub fn is_offered(&self, item: &PlayerItem) -> bool {
        self.offered.contains(&item.id)
    }

    pub fn is_loaded(&self) -> bool {
        self.loaded
    }

    /// How many items of `vnum` the carried inventory holds in total (original `CHARACTER::CountSpecifyItem`).
    pub fn count_of(&self, vnum: u32) -> u32 {
        self.items.iter().filter(|((window, _), item)| *window == WINDOW_INVENTORY && item.vnum == vnum).map(|(_, item)| item.count).sum()
    }

    /// The places in the carried inventory that hold `vnum`, in order.
    pub fn slots_of(&self, vnum: u32) -> Vec<Slot> {
        self.items.iter().filter(|((window, _), item)| *window == WINDOW_INVENTORY && item.vnum == vnum).map(|(slot, _)| *slot).collect()
    }

    /// Takes every item the character has (worn ones included).
    pub fn take_all(&mut self) -> Vec<PlayerItem> {
        std::mem::take(&mut self.items).into_values().collect()
    }

    pub fn len(&self) -> usize {
        self.items.len()
    }

    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    pub fn get(&self, slot: Slot) -> Option<&PlayerItem> {
        self.items.get(&slot)
    }

    pub fn take(&mut self, slot: Slot) -> Option<PlayerItem> {
        self.items.remove(&slot)
    }

    /// A stack of carried items of this vnum that still has room for `needed` more (stacks are kept below `limit`).
    pub fn stack_with_room(&self, vnum: u32, needed: u32, limit: u32) -> Option<Slot> {
        self.items.iter().find(|((window, _), item)| *window == WINDOW_INVENTORY && item.vnum == vnum && item.count + needed <= limit && !self.is_offered(item)).map(|(slot, _)| *slot)
    }

    /// Puts an item on the cell its `window` and `pos` name, replacing nothing (the cell must be free).
    pub fn put(&mut self, item: PlayerItem) {
        self.items.insert((item.window, item.pos), item);
    }

    /// The packets that put the carried and worn items and the dragon soul stones into the client's windows (other windows, like the safebox,
    /// are shown when they are opened).
    pub fn item_set_packets(&self, tables: Option<&BootTables>) -> Vec<ItemSet> {
        self.items.values().filter(|item| matches!(item.window, WINDOW_INVENTORY | WINDOW_EQUIPMENT | WINDOW_DRAGON_SOUL)).map(|item| item_set_packet(item, tables)).collect()
    }
}

/// How many rows of cells an item covers (original `GetSize`); one when the item table is not known.
pub fn item_size(item: &PlayerItem, tables: Option<&BootTables>) -> u8 {
    tables.and_then(|tables| tables.item(item.vnum)).map_or(1, |proto| proto.size.max(1))
}

/// Where the client finds a slot: the worn items sit in the inventory window behind the carried cells (original
/// `INVENTORY_MAX_NUM + wear cell`), while the db service stores them in the equipment window.
pub fn client_cell(slot: Slot) -> ItemPos {
    match slot {
        (WINDOW_EQUIPMENT, wear) => ItemPos { window_type: WINDOW_INVENTORY, cell: INVENTORY_CELL_COUNT + wear },
        (window, cell) => ItemPos { window_type: window, cell },
    }
}

/// Reverse of [`client_cell`]; `None` for windows this service does not handle and cells no window has.
pub fn slot_of_client_cell(cell: &ItemPos) -> Option<Slot> {
    match cell.window_type {
        WINDOW_INVENTORY if WORN_CELLS.contains(&u32::from(cell.cell)) => Some((WINDOW_EQUIPMENT, cell.cell - INVENTORY_CELL_COUNT)),
        WINDOW_INVENTORY if is_carried_cell(cell.cell) => Some((WINDOW_INVENTORY, cell.cell)),
        WINDOW_DRAGON_SOUL if u32::from(cell.cell) < DRAGON_SOUL_INVENTORY_MAX_NUM => Some((WINDOW_DRAGON_SOUL, cell.cell)),
        _ => None,
    }
}

/// A brand-new item of `vnum` (original `ITEM_MANAGER::CreateItem` for an item that did not exist before): it opens
/// as many free sockets as its table says (`gain_socket_pct` is a count despite its name; original
/// `AlterToSocketItem`, at most six). Items that come back as they were (dropped and picked up again, moved) keep
/// their own sockets and do not go through here.
pub fn new_item(vnum: u32, count: u32, tables: Option<&BootTables>) -> PlayerItem {
    let mut item = PlayerItem { vnum, count, ..PlayerItem::default() };
    let free_sockets = tables.and_then(|tables| tables.item(vnum)).map_or(0, |proto| usize::from(proto.gain_socket_pct)).min(item.sockets.len());
    item.sockets[..free_sockets].fill(1);
    item
}

/// [`new_item`] with the random bonuses a brand-new item gets (original `CreateItem`: addon, magic item; see
/// [`crate::item_attributes::bless_new_item`]); a dragon soul stone its own bonuses and its time.
pub fn new_item_with_bonuses(vnum: u32, count: u32, tables: Option<&BootTables>, bonuses: crate::item_attributes::NewItemBonuses, random: &mut fastrand::Rng) -> PlayerItem {
    let mut item = new_item(vnum, count, tables);
    if let Some((tables, proto)) = tables.and_then(|tables| Some((tables, tables.item(vnum)?))) {
        crate::item_attributes::bless_new_item(&mut item.attr, proto, &tables.item_attributes, bonuses, random);
        if dragon_soul::is_stone(proto) {
            dragon_soul::initialize(&mut item, proto, &tables.dragon_soul, random);
        }
    }
    item
}

/// The random base bonuses a brand-new item of `vnum` rolls (original Owsap `CreateItem`, see
/// [`crate::item_apply_random`]); nothing for an item whose table row has no `APPLY_RANDOM`.
pub fn roll_random_applies(vnum: u32, tables: Option<&BootTables>, random: &mut fastrand::Rng) -> RandomApplies {
    tables.and_then(|tables| Some(tables.item_apply_random.roll_item(tables.item(vnum)?, random))).unwrap_or_default()
}

/// Original `packet_item_set`: an item appears in a cell.
pub fn item_set_packet(item: &PlayerItem, tables: Option<&BootTables>) -> ItemSet {
    let proto = tables.and_then(|tables| tables.item(item.vnum));
    ItemSet {
        header: game_to_client::ITEM_SET,
        cell: client_cell((item.window, item.pos)),
        vnum: item.vnum,
        count: i16::try_from(item.count).unwrap_or(i16::MAX),
        flags: proto.map_or(0, |proto| proto.flags),
        anti_flags: proto.map_or(0, |proto| proto.anti_flags),
        highlight: false,
        sockets: item.sockets,
        attr: item.attr.clone(),
        // The rolled random base bonuses (HyunaSF extension of the packet, `docs/plans/apply-random.md` AR4).
        apply_random: item.apply_random.clone(),
        look: item.look,
    }
}

/// [`item_set_packet`] for an item that is new to the character (picked up, bought, given): the client makes it
/// stand out in the inventory until the player has looked at it.
pub fn new_item_set_packet(item: &PlayerItem, tables: Option<&BootTables>) -> ItemSet {
    ItemSet { highlight: true, ..item_set_packet(item, tables) }
}

/// Original `TPacketGCItemDelDeprecated`: a cell becomes empty (the packet looks like an empty item).
pub fn item_delete_packet(slot: Slot) -> ItemDelDeprecated {
    ItemDelDeprecated { header: game_to_client::ITEM_DEL, cell: client_cell(slot), ..ItemDelDeprecated::default() }
}

/// What one player action did to the items: a line for the chat window, packets for the client and the items the
/// db service has to store.
#[derive(Debug, Default)]
pub struct ItemChange {
    pub info_line: Option<&'static str>,
    pub packets: Vec<Vec<u8>>,
    pub saves: Vec<PlayerItem>,
    /// The character looks different now (the others have to be told).
    pub appearance_changed: bool,
    /// The character got on or off a mount. The client reads the mount only when a character appears, so everybody
    /// has to see it appear again; the update packet alone would leave it on foot.
    pub mount_changed: bool,
    /// Looks the character had on the way (a swapped weapon is bare-handed for a moment); the players in sight get
    /// them before the final look, because the client only lets go of the old weapon when it sees it taken away.
    pub intermediate_looks: Vec<Vec<u8>>,
    /// Items that are gone for good (item ids): the db service deletes them.
    pub destroys: Vec<u32>,
    /// Effects everybody in sight sees on the character (potion sparkles, ...).
    pub shown_to_all: Vec<Vec<u8>>,
    /// New items that did not fit into the inventory: they fall at the character's feet and belong to it for a
    /// while (original `AutoGiveItem` -> `AddToGround`).
    pub to_ground: Vec<PlayerItem>,
}

impl ItemChange {
    /// Adds what a later step of the same action did. A line the first step has for the chat window stays.
    pub fn append(&mut self, later: ItemChange) {
        self.info_line = self.info_line.or(later.info_line);
        self.packets.extend(later.packets);
        self.saves.extend(later.saves);
        self.appearance_changed |= later.appearance_changed;
        self.mount_changed |= later.mount_changed;
        self.intermediate_looks.extend(later.intermediate_looks);
        self.destroys.extend(later.destroys);
        self.shown_to_all.extend(later.shown_to_all);
        self.to_ground.extend(later.to_ground);
    }

    /// An item that changed many times is stored once, as it is in the end.
    pub fn keep_last_saves(&mut self) {
        let mut stored = BTreeSet::new();
        self.saves.reverse();
        self.saves.retain(|item| stored.insert(item.id));
        self.saves.reverse();
    }
}

#[cfg(test)]
#[path = "../../../tests/unit/game/inventory.rs"]
mod tests;
