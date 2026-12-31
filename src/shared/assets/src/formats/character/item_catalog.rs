//! Everything the client knows about an item for drawing it, merged from its three tables. Port of the lookup side
//! of `CItemManager` (`GameLib/ItemManager.cpp`) and of the fields of `CItemData` the character code reads.
//!
//! ```text
//! item_list.txt                    vnum -> icon, model            (LoadItemList: creates the entry)
//! locale/<language>/item_proto     vnum -> type, sub type, values (LoadItemTable: fills / creates the entry)
//! item_scale.txt                   vnum + job + sex -> sash scale (LoadItemScale)
//! ```
//!
//! The quirks of the original are kept because they decide what is drawn:
//!
//! * An item that is only in `item_list.txt` still exists, with a zeroed table: type 0 and sub type 0, which the
//!   weapon code reads as "one handed sword".
//! * An item that is only in `item_proto` exists without a model (the client gives it an icon, never a model).
//! * A `vnum~range` row answers for the vnums strictly between `vnum` and `vnum + range`
//!   (`CItemManager::GetItemDataPointer` compares with `<` on both sides); `vnum` itself is found directly.
//! * The item's "sub model" (`m_strSubModelFileName`, drawn in the left hand and for sashes) is never set by any
//!   loader, so `CItemData::GetSubModelThing` always falls back to the model. There is one model per item.

use std::collections::HashMap;

use anyhow::{Context, Result};

use super::item_list::{ITEM_LIST_PATH, ItemAssetTable};
use super::item_scale::{ITEM_SCALE_PATH, ItemScale, ItemScaleTable};
use crate::client_pack::PackCollection;
use crate::client_pack::keys::ITEM_PROTO_KEY;
use crate::formats::client_proto::{ClientItemDetails, ClientItemTable};
use crate::formats::code_page::{CodePage, TextEncoding};
use crate::formats::motion::player_motion_table::PlayerRace;

/// The file of a language folder with the items' descriptions.
const ITEM_DESCRIPTIONS_FILE_NAME: &str = "itemdesc.txt";

/// `CItemData::EItemType` values the character code and the game tell items apart by, as the client's `item_proto` holds
/// them. That table was made without the "buffi" type: from [`PET`](item_type::PET) on, every type is one less than the
/// server's `ITEM_*` constant.
pub mod item_type {
    pub const WEAPON: u8 = 1;
    pub const ARMOR: u8 = 2;
    pub const ROD: u8 = 13;
    pub const PICK: u8 = 24;
    pub const COSTUME: u8 = 28;
    /// The server's `ITEM_PET` is 36.
    pub const PET: u8 = 35;
    /// The server's `ITEM_SHINING` is 37.
    pub const SHINING: u8 = 36;
}

/// `CItemData::EArmorSubTypes`.
pub mod armor_sub_type {
    pub const BODY: u8 = 0;
}

/// `CItemData::ECostumeSubTypes` (with `ENABLE_ACCE_COSTUME_SYSTEM` and `ENABLE_WEAPON_COSTUME_SYSTEM`).
pub mod costume_sub_type {
    pub const BODY: u8 = 0;
    pub const HAIR: u8 = 1;
    pub const SASH: u8 = 3;
    pub const WEAPON: u8 = 4;
}

/// The value slot that holds the shape number of a body armor / costume (`SHAPE_VALUE_SLOT_INDEX`,
/// `__ArmorVnumToShape`), the hair number of a hair costume and the weapon type of a weapon costume
/// (`CItemData::GetWeaponType`).
pub const LOOK_VALUE_INDEX: usize = 3;

/// The model an item without one of its own lies on the ground as: a bag (`CItemData::SetDefaultItemData`).
pub const DEFAULT_DROP_MODEL_PATH: &str = "d:/ymir work/item/etc/item_bag.gr2";

/// One item as the client holds it (`CItemData`).
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct ItemEntry {
    pub vnum: u32,
    /// Not zero for a `vnum~range` row of the table.
    pub vnum_range: u32,
    /// False when the item is only in `item_list.txt`; `details` is then all zero, as in the client.
    pub in_item_table: bool,
    /// The translated name players see; empty when the item is only in `item_list.txt`.
    pub name: String,
    pub details: ClientItemDetails,
    /// What the item is, in a sentence or two (`itemdesc.txt`); empty for most items.
    pub description: String,
    /// What the item is for, in a few words (`itemdesc.txt`).
    pub summary: String,
    /// Icon path, when `item_list.txt` names the item.
    pub icon_path: Option<String>,
    /// Model path as written in `item_list.txt` (fourth column).
    pub model_path: Option<String>,
}

impl ItemEntry {
    /// `CItemData::GetSpecularPowerf`.
    pub fn specular_power(&self) -> f32 {
        f32::from(self.details.specular) / 100.0
    }

    /// The look value: shape number, hair number or weapon type, depending on the item ([`LOOK_VALUE_INDEX`]).
    pub fn look_value(&self) -> i32 {
        self.details.values[LOOK_VALUE_INDEX]
    }

    /// The model the item is shown with while it lies on the ground (`CItemData::GetDropModelThing`): its own
    /// model, else the bag.
    pub fn drop_model_path(&self) -> &str {
        self.model_path.as_deref().unwrap_or(DEFAULT_DROP_MODEL_PATH)
    }

    pub fn is_costume(&self, sub_type: u8) -> bool {
        self.details.item_type == item_type::COSTUME && self.details.sub_type == sub_type
    }
}

/// The merged item tables (`CItemManager::m_ItemMap` + `m_vec_ItemRange`).
#[derive(Debug, Clone, Default)]
pub struct ItemCatalog {
    items: HashMap<u32, ItemEntry>,
    /// Vnums of the `vnum~range` rows, in table order (the client scans them in this order).
    range_vnums: Vec<u32>,
    scales: ItemScaleTable,
}

impl ItemCatalog {
    /// Merges the tables in the client's order: the asset list creates the entries, the item table fills them.
    /// A `_gf` item table gives names only, so its entries keep zeroed details. The names are decoded from
    /// `code_page` (the one of the table's language).
    pub fn new(item_table: &ClientItemTable, asset_table: &ItemAssetTable, scales: ItemScaleTable, code_page: CodePage) -> Self {
        let mut catalog = Self { scales, ..Self::default() };
        for (vnum, assets) in asset_table.iter() {
            catalog.items.insert(vnum, ItemEntry { vnum, icon_path: Some(assets.icon_path.clone()), model_path: assets.model_path.clone(), ..ItemEntry::default() });
        }
        for record in item_table.records() {
            let entry = catalog.items.entry(record.vnum()).or_insert_with(|| ItemEntry { vnum: record.vnum(), ..ItemEntry::default() });
            entry.in_item_table = true;
            entry.vnum_range = record.vnum_range();
            entry.name = code_page.decode(record.name_bytes());
            entry.details = record.details().unwrap_or_default();
            if entry.vnum_range != 0 {
                catalog.range_vnums.push(entry.vnum);
            }
        }
        catalog
    }

    /// Reads the tables from the packs. `language` is the locale folder (`tr`, `en`, ...). A missing
    /// `item_list.txt` / `item_scale.txt` / `itemdesc.txt` leaves that part empty; a missing or broken item table is an error.
    pub fn from_packs(packs: &PackCollection, language: &str) -> Result<Self> {
        let item_table_path = format!("locale/{language}/item_proto");
        let item_table = ClientItemTable::decode(&packs.read(&item_table_path)?, &ITEM_PROTO_KEY).with_context(|| format!("'{item_table_path}' okunamadı"))?;
        let asset_table = packs.read(ITEM_LIST_PATH).map(|bytes| ItemAssetTable::parse(&bytes)).unwrap_or_default();
        let scales = packs.read(ITEM_SCALE_PATH).map(|bytes| ItemScaleTable::parse(&bytes)).unwrap_or_default();
        let code_page = CodePage::for_language_code(language);
        let mut catalog = Self::new(&item_table, &asset_table, scales, code_page);
        if let Ok(descriptions) = packs.read(&format!("locale/{language}/{ITEM_DESCRIPTIONS_FILE_NAME}")) {
            catalog.add_descriptions(&descriptions, code_page);
        }
        Ok(catalog)
    }

    /// Takes the descriptions of `itemdesc.txt`: a line per item with its vnum, its name (unused: the item table
    /// has it), its description and its summary, tabs between them; the last two may be missing. Items the
    /// catalog does not have are skipped.
    pub fn add_descriptions(&mut self, file_content: &[u8], code_page: CodePage) {
        let content = TextEncoding::detect_in_lines(file_content, code_page).decode(file_content);
        for line in content.lines() {
            let mut fields = line.split('\t');
            let Some(entry) = fields.next().and_then(|vnum| vnum.trim().parse::<u32>().ok()).and_then(|vnum| self.items.get_mut(&vnum)) else { continue };
            let mut text_field = || fields.next().map(str::trim).unwrap_or_default().to_owned();
            let _name = text_field();
            (entry.description, entry.summary) = (text_field(), text_field());
        }
    }

    /// Replaces the sash scale table.
    pub fn set_scales(&mut self, scales: ItemScaleTable) {
        self.scales = scales;
    }

    /// Adds or replaces one item (tests, tools).
    pub fn insert(&mut self, entry: ItemEntry) {
        self.range_vnums.retain(|vnum| *vnum != entry.vnum);
        if entry.vnum_range != 0 {
            self.range_vnums.push(entry.vnum);
        }
        self.items.insert(entry.vnum, entry);
    }

    /// `CItemManager::GetItemDataPointer`: vnum 0 is never an item; otherwise the exact entry, else the first range
    /// row with `row.vnum < vnum < row.vnum + row.range`.
    pub fn get(&self, vnum: u32) -> Option<&ItemEntry> {
        if vnum == 0 {
            return None;
        }
        self.items.get(&vnum).or_else(|| self.range_vnums.iter().filter_map(|range_vnum| self.items.get(range_vnum)).find(|entry| entry.vnum < vnum && u64::from(vnum) < u64::from(entry.vnum) + u64::from(entry.vnum_range)))
    }

    /// How `vnum` is scaled on `race` (`CItemData::GetItemScaleVector`); `None` when `item_scale.txt` has no line.
    pub fn scale(&self, vnum: u32, race: PlayerRace) -> Option<ItemScale> {
        self.scales.get(vnum, race)
    }

    /// Every item, in no particular order.
    pub fn iter(&self) -> impl Iterator<Item = &ItemEntry> {
        self.items.values()
    }

    pub fn len(&self) -> usize {
        self.items.len()
    }

    pub fn is_empty(&self) -> bool {
        self.items.is_empty()
    }
}

#[cfg(test)]
#[path = "../../../../../../tests/unit/shared/assets/formats/character/item_catalog.rs"]
mod tests;
