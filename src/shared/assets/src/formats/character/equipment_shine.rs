//! The glow of worn equipment (`shining.txt` at the pack root): which effect plays on an outfit, a held weapon or a sash,
//! by the vnum of the item. The file came with the winter costume sets and grew with the wardrobe packs; the client this
//! project is ported from has no reader for it. Its own glows are items the server names beside the equipment
//! (`CInstanceBase::AttachShiningEffect`, `ENABLE_SHINING_SYSTEM`); how they are hung on the hands is where the rule of
//! [`WeaponAppearance::hand_bones`] comes from.
//!
//! One entry per line: `vnum  "path of the .mse file"  ["bone"]`, separated by tabs or spaces. The bone is for what is
//! drawn around a bone of its own (wings that are nothing but an effect); without it the glow hangs where that kind of
//! equipment always does. A later line of the same vnum replaces an earlier one.
//!
//! [`WeaponAppearance::hand_bones`]: super::appearance::WeaponAppearance::hand_bones

use std::collections::HashMap;

use crate::formats::eter_pack_index::normalize_pack_path;
use crate::formats::latin1::decode_latin1;
use crate::formats::token_text::split_line;

/// Where the table is.
pub const EQUIPMENT_SHINE_PATH: &str = "shining.txt";

/// The glow of one item.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EquipmentShineEntry {
    /// Pack path of the effect.
    pub effect_file: String,
    /// The bone the effect is made for; `None` for the usual place of the equipment.
    pub bone_name: Option<String>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct EquipmentShineTable {
    entries: HashMap<u32, EquipmentShineEntry>,
    /// Lines that are no entry (1 based line numbers).
    pub rejected_lines: Vec<usize>,
}

impl EquipmentShineTable {
    pub fn parse(bytes: &[u8]) -> Self {
        let mut table = Self::default();
        for (line_index, line) in decode_latin1(bytes).lines().enumerate().filter(|(_, line)| !line.trim().is_empty()) {
            let tokens = split_line(line).unwrap_or_default();
            let parsed = match tokens.as_slice() {
                [vnum, effect_file] => Some((vnum, effect_file, None)),
                [vnum, effect_file, bone_name] if !bone_name.is_empty() => Some((vnum, effect_file, Some(bone_name.to_string()))),
                _ => None,
            };
            match parsed.and_then(|(vnum, effect_file, bone_name)| Some((vnum.parse::<u32>().ok()?, effect_file, bone_name))) {
                Some((vnum, effect_file, bone_name)) if !effect_file.is_empty() => {
                    table.entries.insert(vnum, EquipmentShineEntry { effect_file: normalize_pack_path(effect_file), bone_name });
                }
                _ => table.rejected_lines.push(line_index + 1),
            }
        }
        table
    }

    /// The glow of the item `vnum`; `None` for one that does not glow.
    pub fn shine_of(&self, vnum: u32) -> Option<&EquipmentShineEntry> {
        self.entries.get(&vnum)
    }

    /// Every glowing item and its glow, in no particular order.
    pub fn iter(&self) -> impl Iterator<Item = (u32, &EquipmentShineEntry)> {
        self.entries.iter().map(|(vnum, entry)| (*vnum, entry))
    }

    pub fn len(&self) -> usize {
        self.entries.len()
    }

    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }
}

#[cfg(test)]
#[path = "../../../../../../tests/unit/shared/assets/formats/character/equipment_shine.rs"]
mod tests;
