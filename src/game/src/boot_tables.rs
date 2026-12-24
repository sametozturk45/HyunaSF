//! The tables the db service sends once at boot (`DG_BOOT`, original `CInputDB::Boot`), as far as this service
//! uses them: items, monster names, refine recipes, banned words and the game masters.
//!
//! Layout (see the db service's `boot_packet`): `u32 total_size | u8 version | sections | u16 0xFFFF`, every
//! section `u16 element_size | u16 element_count | elements`. The element size is checked against the size this
//! build expects, so a db and a game service built from different table layouts refuse to talk instead of
//! misreading each other.

use std::collections::{HashMap, HashSet};
use std::sync::{Arc, RwLock};

use bytes::Buf;
use hyunasf_protocol::generated::tables::{AdminInfo, BanwordTable, ItemAttrTable, ItemIDRangeTable, ItemTable, MobTable, RefineTable, ShopTable, SkillTable};
use hyunasf_protocol::wire::{WireCodec, WireError};
use thiserror::Error;

use crate::dragon_soul_table::DragonSoulTable;
use crate::item_apply_random::{ItemApplyRandomError, ItemApplyRandomTable};
use crate::item_attributes::AttributeTable;

/// Packet format version this service understands (original `bPacketVersion`).
const BOOT_PACKET_VERSION: u8 = 6;

#[derive(Debug, Error)]
pub enum BootTablesError {
    #[error("boot packet version {0} is not the expected {BOOT_PACKET_VERSION}")]
    Version(u8),
    #[error("boot packet ends inside {0}")]
    Truncated(&'static str),
    #[error("section `{section}` has elements of {announced} bytes, this build expects {expected}")]
    ElementSize { section: &'static str, announced: usize, expected: usize },
    #[error("malformed element in section `{section}`: {source}")]
    Element { section: &'static str, source: WireError },
}

/// What the boot packet carries that the game service works with.
#[derive(Debug, Default)]
pub struct BootTables {
    pub items: HashMap<u32, ItemTable>,
    /// Items that stand for a whole range of vnums (original `dwVnumRange`: refine levels of one item).
    pub item_ranges: Vec<(u32, u32)>,
    /// Refine recipes by id (original `CRefineManager`, `refine_proto`); an item names its recipe in `refine_set`.
    pub refines: HashMap<u32, RefineTable>,
    /// The item a refined item comes from, by the refined vnum (original `m_map_ItemRefineFrom`): where a failed
    /// scroll refine sends an item back to.
    pub refined_from: HashMap<u32, u32>,
    /// The NPC shops by shop vnum, and which shop an NPC keeps.
    pub shops: HashMap<u32, ShopTable>,
    pub shop_by_npc: HashMap<u32, u32>,
    /// Every skill by vnum.
    pub skills: HashMap<u32, SkillTable>,
    /// Every monster and NPC by vnum.
    pub mobs: HashMap<u32, MobTable>,
    /// Lower case names of monsters and NPCs; no character may be named like one.
    pub mob_names: HashSet<String>,
    /// Lower case words that no name or chat line may contain.
    pub banned_words: Vec<String>,
    pub admins: Vec<AdminInfo>,
    /// The item ids this core may hand out (original `ITEM_MANAGER::SetMaxItemID`).
    pub item_id_range: Option<ItemIDRangeTable>,
    /// The bonuses weapons and armors can get (`item_attr`, original `g_map_itemAttr`).
    pub item_attributes: AttributeTable,
    /// The groups the random base bonuses roll from (`item_apply_random.txt`; not part of the boot packet: this core
    /// reads the file at start and joins it to every delivery, see [`BootTableStore::complete`]).
    pub item_apply_random: Arc<ItemApplyRandomTable>,
    /// The numbers of the dragon soul stones (`dragon_soul_table.txt`; read at start and joined like the one above).
    pub dragon_soul: Arc<DragonSoulTable>,
}

impl BootTables {
    /// Looks an item up by vnum, falling back to the item whose range contains it (original `GetTable`).
    pub fn item(&self, vnum: u32) -> Option<&ItemTable> {
        self.items.get(&vnum).or_else(|| {
            let (base, _) = self.item_ranges.iter().find(|(base, range)| vnum >= *base && vnum < base + range)?;
            self.items.get(base)
        })
    }

    pub fn item_count(&self) -> usize {
        self.items.len()
    }

    /// Decodes the payload of `DG_BOOT`.
    pub fn decode(payload: &[u8]) -> Result<Self, BootTablesError> {
        let mut input = payload;
        if input.remaining() < 5 {
            return Err(BootTablesError::Truncated("the header"));
        }
        let _total_size = input.get_u32_le();
        let version = input.get_u8();
        if version != BOOT_PACKET_VERSION {
            return Err(BootTablesError::Version(version));
        }

        let mobs: Vec<MobTable> = read_section(&mut input, "mobs")?;
        let items: Vec<ItemTable> = read_section(&mut input, "items")?;
        let shops: Vec<ShopTable> = read_section(&mut input, "shops")?;
        let skills: Vec<SkillTable> = read_section(&mut input, "skills")?;
        let refines: Vec<RefineTable> = read_section(&mut input, "refines")?;
        let item_attributes: Vec<ItemAttrTable> = read_section(&mut input, "item attributes")?;
        // Rare and costume attributes: not used yet (no rare bonus or costume bonus item is ported).
        for section in ["rare attributes", "costume attributes"] {
            skip_section(&mut input, section, 1)?;
        }
        let banwords: Vec<BanwordTable> = read_section(&mut input, "banwords")?;
        // Lands, object protos, objects, the server time, the item id ranges (two elements under a count of one),
        // and the game master hosts.
        for section in ["lands", "object protos", "objects"] {
            skip_section(&mut input, section, 1)?;
        }
        if input.remaining() < 4 {
            return Err(BootTablesError::Truncated("the server time"));
        }
        input.advance(4);
        // The section says one element but carries two: the working range and a spare one.
        let (range_size, _) = read_section_header(&mut input, "item id ranges")?;
        if range_size != ItemIDRangeTable::WIRE_SIZE {
            return Err(BootTablesError::ElementSize { section: "item id ranges", announced: range_size, expected: ItemIDRangeTable::WIRE_SIZE });
        }
        if input.remaining() < range_size * 2 {
            return Err(BootTablesError::Truncated("item id ranges"));
        }
        let item_id_range = ItemIDRangeTable::decode(&mut input).map_err(|source| BootTablesError::Element { section: "item id ranges", source })?;
        input.advance(range_size);
        skip_section(&mut input, "gm hosts", 1)?;
        let admins: Vec<AdminInfo> = read_section(&mut input, "admins")?;

        let mob_names = mobs.iter().map(|mob| mob.name.to_text_lossy().to_lowercase()).collect();
        let banned_words = banwords.iter().map(|word| word.word.to_text_lossy().to_lowercase()).filter(|word| !word.is_empty()).collect();
        let item_ranges = items.iter().filter(|item| item.vnum_range > 0).map(|item| (item.vnum, item.vnum_range)).collect();
        // When two items refine into the same one, the first in table order counts (original `emplace`).
        let mut refined_from = HashMap::new();
        for item in items.iter().filter(|item| item.refined_vnum != 0) {
            refined_from.entry(item.refined_vnum).or_insert(item.vnum);
        }
        let refines = refines.into_iter().map(|refine| (refine.id, refine)).collect();
        let items = items.into_iter().map(|item| (item.vnum, item)).collect();
        let mobs = mobs.into_iter().map(|mob| (mob.vnum, mob)).collect();
        let skills = skills.into_iter().map(|skill| (skill.vnum, skill)).collect();
        // An NPC keeps the first shop that names it (original `m_map_pkShopByNPCVnum.emplace`).
        let mut shop_by_npc = HashMap::new();
        for shop in &shops {
            shop_by_npc.entry(shop.npc_vnum).or_insert(shop.vnum);
        }
        let shops = shops.into_iter().map(|shop| (shop.vnum, shop)).collect();
        let item_attributes = AttributeTable::new(item_attributes);
        Ok(Self { items, item_ranges, refines, refined_from, shops, shop_by_npc, skills, mobs, mob_names, banned_words, admins, item_id_range: Some(item_id_range), item_attributes, item_apply_random: Arc::default(), dragon_soul: Arc::default() })
    }
}

/// Reads `u16 element_size | u16 count | elements` and decodes the elements.
fn read_section<T: WireCodec>(input: &mut &[u8], section: &'static str) -> Result<Vec<T>, BootTablesError> {
    let (size, count) = read_section_header(input, section)?;
    if size != T::WIRE_SIZE {
        return Err(BootTablesError::ElementSize { section, announced: size, expected: T::WIRE_SIZE });
    }
    if input.remaining() < size * count {
        return Err(BootTablesError::Truncated(section));
    }
    (0..count).map(|_| T::decode(input).map_err(|source| BootTablesError::Element { section, source })).collect()
}

/// Steps over a section this service does not use. `elements_per_count` is 2 for the one section whose count
/// understates its elements.
fn skip_section(input: &mut &[u8], section: &'static str, elements_per_count: usize) -> Result<(), BootTablesError> {
    let (size, count) = read_section_header(input, section)?;
    let bytes = size * count * elements_per_count;
    if input.remaining() < bytes {
        return Err(BootTablesError::Truncated(section));
    }
    input.advance(bytes);
    Ok(())
}

fn read_section_header(input: &mut &[u8], section: &'static str) -> Result<(usize, usize), BootTablesError> {
    if input.remaining() < 4 {
        return Err(BootTablesError::Truncated(section));
    }
    Ok((usize::from(input.get_u16_le()), usize::from(input.get_u16_le())))
}

/// The tables of the running service. Empty until the db service delivers them; replaced by every `DG_BOOT`.
#[derive(Default)]
pub struct BootTableStore {
    current: RwLock<Option<Arc<BootTables>>>,
    /// Woken when tables are published, for tasks that wait for the first delivery.
    published: tokio::sync::Notify,
    /// The random bonus table this core read at start (empty until [`Self::set_item_apply_random`]).
    item_apply_random: RwLock<Arc<ItemApplyRandomTable>>,
    /// The dragon soul table this core read at start (empty until [`Self::set_dragon_soul`]).
    dragon_soul: RwLock<Arc<DragonSoulTable>>,
}

impl BootTableStore {
    /// The random bonus table of this core; every later delivery of the db service is joined to it.
    pub fn set_item_apply_random(&self, table: ItemApplyRandomTable) {
        *self.item_apply_random.write().expect("boot tables poisoned") = Arc::new(table);
    }

    /// The dragon soul table of this core; every later delivery of the db service is joined to it.
    pub fn set_dragon_soul(&self, table: DragonSoulTable) {
        *self.dragon_soul.write().expect("boot tables poisoned") = Arc::new(table);
    }

    /// Joins a delivery of the db service to the tables this core read itself and checks that every item rolling from a group
    /// finds it there. An item table the random table does not cover is refused: the core must not run with items
    /// that silently roll nothing (`docs/plans/apply-random.md`).
    pub fn complete(&self, mut tables: BootTables) -> Result<BootTables, ItemApplyRandomError> {
        let random = Arc::clone(&self.item_apply_random.read().expect("boot tables poisoned"));
        random.check_items(tables.items.values())?;
        tables.item_apply_random = random;
        tables.dragon_soul = Arc::clone(&self.dragon_soul.read().expect("boot tables poisoned"));
        Ok(tables)
    }

    pub fn publish(&self, tables: BootTables) {
        *self.current.write().expect("boot tables poisoned") = Some(Arc::new(tables));
        self.published.notify_waiters();
    }

    /// Waits until the first tables arrived (returns at once when they already have).
    pub async fn wait_for_tables(&self) -> Arc<BootTables> {
        loop {
            // Register for the wake-up before looking, so a publish in between is not missed.
            let notified = self.published.notified();
            tokio::pin!(notified);
            notified.as_mut().enable();
            if let Some(tables) = self.current() {
                return tables;
            }
            notified.await;
        }
    }

    /// The tables, once they arrived.
    pub fn current(&self) -> Option<Arc<BootTables>> {
        self.current.read().expect("boot tables poisoned").clone()
    }
}

#[cfg(test)]
#[path = "../../../tests/unit/game/boot_tables.rs"]
mod tests;
