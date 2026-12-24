//! The glow of weapon costumes (`shining.txt` at the pack root): which effect plays on a held weapon, by its vnum. The
//! file came with the winter costume sets (`hyunasf_costumes` pack); the client this project is ported from has no
//! reader for it. Its own glows are items the server names beside the weapon (`CInstanceBase::AttachShiningEffect`,
//! `ENABLE_SHINING_SYSTEM`); how they are hung on the hands is where the rule of [`WeaponAppearance::shine_bones`]
//! comes from.
//!
//! One entry per line: `vnum  "path of the .mse file"`, separated by tabs or spaces. A later line of the same vnum
//! replaces an earlier one.
//!
//! [`WeaponAppearance::shine_bones`]: super::appearance::WeaponAppearance::shine_bones

use std::collections::HashMap;

use crate::formats::eter_pack_index::normalize_pack_path;
use crate::formats::latin1::decode_latin1;
use crate::formats::token_text::split_line;

/// Where the table is.
pub const WEAPON_SHINE_PATH: &str = "shining.txt";

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct WeaponShineTable {
    effect_files: HashMap<u32, String>,
    /// Lines that are no entry (1 based line numbers).
    pub rejected_lines: Vec<usize>,
}

impl WeaponShineTable {
    pub fn parse(bytes: &[u8]) -> Self {
        let mut table = Self::default();
        for (line_index, line) in decode_latin1(bytes).lines().enumerate().filter(|(_, line)| !line.trim().is_empty()) {
            let tokens = split_line(line).unwrap_or_default();
            match tokens.as_slice() {
                [vnum, effect_file] if !effect_file.is_empty() && vnum.parse::<u32>().is_ok() => {
                    table.effect_files.extend(vnum.parse().ok().map(|vnum: u32| (vnum, normalize_pack_path(effect_file))));
                }
                _ => table.rejected_lines.push(line_index + 1),
            }
        }
        table
    }

    /// Pack path of the effect that plays on the weapon `vnum`; `None` for a weapon that does not glow.
    pub fn effect_file(&self, vnum: u32) -> Option<&str> {
        self.effect_files.get(&vnum).map(String::as_str)
    }

    /// Every glowing weapon and its effect, in no particular order.
    pub fn iter(&self) -> impl Iterator<Item = (u32, &str)> {
        self.effect_files.iter().map(|(vnum, effect_file)| (*vnum, effect_file.as_str()))
    }

    pub fn len(&self) -> usize {
        self.effect_files.len()
    }

    pub fn is_empty(&self) -> bool {
        self.effect_files.is_empty()
    }
}

#[cfg(test)]
#[path = "../../../../../../tests/unit/shared/assets/formats/character/weapon_shine.rs"]
mod tests;
