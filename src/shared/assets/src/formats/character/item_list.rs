//! The client's item asset table (`item_list.txt`): which icon and which 3D model an item vnum uses.
//! Corresponds to `GameLib/ItemManager.cpp` (`CItemManager::LoadItemList`). The client reads the file at the pack
//! root ([`ITEM_LIST_PATH`]; `ENABLE_LOAD_ITEM_LIST_FROM_ROOT` in `UserInterface/PythonApplication.cpp`), not the
//! `locale/<language>/item_list.txt` copies.
//!
//! One item per line, tab separated: `vnum  TYPE  icon_path  [model_path]`. The client only accepts lines with three or
//! four fields and ignores the type field; later lines replace earlier ones.

use std::collections::HashMap;

use crate::formats::latin1::decode_latin1;

/// Where the client loads the table from.
pub const ITEM_LIST_PATH: &str = "item_list.txt";

/// The assets of one item.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ItemAssets {
    /// The list's own category (`WEAPON`, `ARMOR`, `ETC`, ...); informational, the client ignores it.
    pub category: String,
    /// Icon image path inside the packs.
    pub icon_path: String,
    /// Model (`.gr2`) path inside the packs, when the item has one.
    pub model_path: Option<String>,
}

#[derive(Debug, Clone, Default)]
pub struct ItemAssetTable {
    assets: HashMap<u32, ItemAssets>,
    /// Lines the client would reject (1 based line numbers).
    pub rejected_lines: Vec<usize>,
}

impl ItemAssetTable {
    pub fn parse(bytes: &[u8]) -> Self {
        let text = decode_latin1(bytes);
        let mut table = Self::default();
        for (line_index, line) in text.lines().enumerate() {
            let fields: Vec<&str> = line.split('\t').map(str::trim).filter(|field| !field.is_empty()).collect();
            if fields.is_empty() {
                continue;
            }
            let vnum = fields[0].parse::<u32>().ok();
            match (vnum, fields.len()) {
                (Some(vnum), 3 | 4) => {
                    let model_path = fields.get(3).map(|path| (*path).to_string());
                    table.assets.insert(vnum, ItemAssets { category: fields[1].to_string(), icon_path: fields[2].to_string(), model_path });
                }
                _ => table.rejected_lines.push(line_index + 1),
            }
        }
        table
    }

    pub fn get(&self, vnum: u32) -> Option<&ItemAssets> {
        self.assets.get(&vnum)
    }

    /// Every item of the table, in no particular order.
    pub fn iter(&self) -> impl Iterator<Item = (u32, &ItemAssets)> {
        self.assets.iter().map(|(vnum, assets)| (*vnum, assets))
    }

    pub fn len(&self) -> usize {
        self.assets.len()
    }

    pub fn is_empty(&self) -> bool {
        self.assets.is_empty()
    }
}

#[cfg(test)]
#[path = "../../../../../../tests/unit/shared/assets/formats/character/item_list.rs"]
mod tests;
