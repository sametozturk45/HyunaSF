//! The client's sash scale table (`item_scale.txt`): how large a shoulder sash is drawn on each job and sex.
//! Corresponds to `CItemManager::LoadItemScale` (`GameLib/ItemManager.cpp`, `ENABLE_ACCE_COSTUME_SYSTEM`). The client
//! reads the file at the pack root ([`ITEM_SCALE_PATH`]; `ENABLE_LOAD_ITEM_SCALE_FROM_ROOT`).
//!
//! One entry per line, tab separated: `vnum  JOB_<NAME>  M|F  scale_x  scale_y  scale_z  [particle_scale]`. Scales
//! are percentages (`100` = unscaled). A line applies to the five grades `vnum ..= vnum + 4` of the sash. Lines with
//! another field count are rejected; an unknown job name counts as the warrior (the client's variable starts at 0).

use std::collections::HashMap;

use crate::formats::latin1::decode_latin1;
use crate::formats::motion::player_motion_table::{PlayerJob, PlayerRace};

/// Where the client loads the table from.
pub const ITEM_SCALE_PATH: &str = "item_scale.txt";
/// A line covers this many consecutive vnums (the grades of one sash; `bGradeMax`).
pub const SASH_GRADE_COUNT: u32 = 5;
/// Scales in the file are percentages.
const PERCENT: f32 = 0.01;

/// The sex half of a player race (`RaceToSex`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum PlayerSex {
    Male,
    Female,
}

impl PlayerSex {
    pub fn of(race: PlayerRace) -> Self {
        match race {
            PlayerRace::WarriorMale | PlayerRace::AssassinMale | PlayerRace::SuraMale | PlayerRace::ShamanMale | PlayerRace::WolfmanMale => Self::Male,
            PlayerRace::WarriorFemale | PlayerRace::AssassinFemale | PlayerRace::SuraFemale | PlayerRace::ShamanFemale => Self::Female,
        }
    }
}

/// How one item is scaled on one job and sex.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ItemScale {
    /// Factors per axis (1.0 = unscaled).
    pub scale: [f32; 3],
    /// Factor for the particles of the item's effects (1.0 when the line has no seventh field).
    pub particle_scale: f32,
}

#[derive(Debug, Clone, Default)]
pub struct ItemScaleTable {
    scales: HashMap<(u32, PlayerJob, PlayerSex), ItemScale>,
    /// Lines the client would reject (1 based line numbers).
    pub rejected_lines: Vec<usize>,
}

impl ItemScaleTable {
    pub fn parse(bytes: &[u8]) -> Self {
        let text = decode_latin1(bytes);
        let mut table = Self::default();
        for (line_index, line) in text.lines().enumerate() {
            let fields: Vec<&str> = line.split('\t').map(str::trim).filter(|field| !field.is_empty()).collect();
            if fields.is_empty() {
                continue;
            }
            if !matches!(fields.len(), 6 | 7) {
                table.rejected_lines.push(line_index + 1);
                continue;
            }
            // `atoi` / `atof`: anything unreadable is 0.
            let vnum = fields[0].parse::<u32>().unwrap_or(0);
            let job = match fields[1] {
                "JOB_ASSASSIN" => PlayerJob::Assassin,
                "JOB_SURA" => PlayerJob::Sura,
                "JOB_SHAMAN" => PlayerJob::Shaman,
                "JOB_WOLFMAN" => PlayerJob::Wolfman,
                _ => PlayerJob::Warrior,
            };
            let sex = if fields[2].starts_with('M') { PlayerSex::Male } else { PlayerSex::Female };
            let number = |field: &str| field.parse::<f32>().unwrap_or(0.0);
            let item_scale = ItemScale { scale: [number(fields[3]) * PERCENT, number(fields[4]) * PERCENT, number(fields[5]) * PERCENT], particle_scale: fields.get(6).map_or(1.0, |field| number(field)) };
            for grade in 0..SASH_GRADE_COUNT {
                table.scales.insert((vnum.saturating_add(grade), job, sex), item_scale);
            }
        }
        table
    }

    /// The scale of `vnum` on `race`; `None` when the file has no line for it (the client then keeps a zero scale).
    pub fn get(&self, vnum: u32, race: PlayerRace) -> Option<ItemScale> {
        self.scales.get(&(vnum, race.job(), PlayerSex::of(race))).copied()
    }

    /// Number of `(vnum, job, sex)` entries.
    pub fn len(&self) -> usize {
        self.scales.len()
    }

    pub fn is_empty(&self) -> bool {
        self.scales.is_empty()
    }
}

#[cfg(test)]
#[path = "../../../../../../tests/unit/shared/assets/formats/character/item_scale.rs"]
mod tests;
