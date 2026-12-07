//! The client's race table (`npclist.txt`) and where a mob / NPC race's files live. Port of
//! `CPythonLoading::__LoadNPCList` (`UserInterface/PythonLoading.cpp`) and `CRaceManager::__LoadRaceData` /
//! `__GetRaceResourcePathes` (`GameLib/RaceManager.cpp`). Player races are not in this table; their files are listed
//! in [`super::player_motion_table`].
//!
//! Tab separated lines; spaces inside names are removed:
//! * `vnum  race_name` – the vnum uses the race `race_name`;
//! * `0  race_name  source_name` – the race lives in the folder of `source_name` (a recoloured variant: its files are
//!   `<base>/<source_name>/<race_name>.msm`).
//!
//! The race description is `<base><folder>/<race_name>.msm` for the first base folder (in a vnum dependent order)
//! where it loads; its motion list is `<base><folder>/<MotionListFileName>` (`motlist.txt`). The season folders hold
//! `shape.msm` instead. A race name starting with `#` names a folder directly (`#d:/x/` -> `d:/x/shape.msm`).

use std::collections::HashMap;

use crate::formats::latin1::decode_latin1;

/// Where one race's files are, for one base folder candidate.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RaceFileLocation {
    /// The folder of the race, ending with `/` (motion files are relative to it).
    pub directory: String,
    /// The race description (`.msm`).
    pub description_file: String,
}

#[derive(Debug, Clone, Default)]
pub struct RaceTable {
    race_name_by_vnum: HashMap<u32, String>,
    source_name_by_race_name: HashMap<String, String>,
}

const GUILD: &str = "d:/ymir work/guild/";
const MONSTER: &str = "d:/ymir work/monster/";
const MONSTER2: &str = "d:/ymir work/monster2/";
const NPC: &str = "d:/ymir work/npc/";
const NPC2: &str = "d:/ymir work/npc2/";
const NPC_PET: &str = "d:/ymir work/npc_pet/";
const NPC_MOUNT: &str = "d:/ymir work/npc_mount/";
/// Tried after the base folders for every race (`@fixme021`); they hold `shape.msm`.
const SEASON_DIRECTORIES: [&str; 4] = ["season1/npc/", "season2/npc/", "season1/monster/", "season2/monster/"];

/// The base folders the client tries for `vnum`, in its order (`__GetRaceResourcePathes`), season folders excluded.
pub fn race_base_directories(vnum: u32) -> [&'static str; 7] {
    let is_guild = (14_000..15_000).contains(&vnum) || vnum == 20_043;
    if is_guild {
        [GUILD, NPC, NPC2, NPC_PET, NPC_MOUNT, MONSTER, MONSTER2]
    } else if vnum > 9000 {
        if vnum >= 30_000 {
            let (first, second) = if (34_028..=34_099).contains(&vnum) { (NPC_PET, NPC2) } else { (NPC2, NPC_PET) };
            [first, second, NPC, NPC_MOUNT, MONSTER, MONSTER2, GUILD]
        } else {
            let (first, second) = if (20_233..=20_299).contains(&vnum) { (NPC_MOUNT, NPC) } else { (NPC, NPC_MOUNT) };
            [first, second, NPC2, NPC_PET, MONSTER, MONSTER2, GUILD]
        }
    } else if vnum == 8507 || vnum == 8510 {
        [MONSTER2, MONSTER, NPC, NPC2, NPC_PET, NPC_MOUNT, GUILD]
    } else if vnum > 8000 {
        [MONSTER, MONSTER2, NPC, NPC2, NPC_PET, NPC_MOUNT, GUILD]
    } else if vnum > 2000 || (1400..=1700).contains(&vnum) {
        [MONSTER2, MONSTER, NPC, NPC2, NPC_PET, NPC_MOUNT, GUILD]
    } else {
        [MONSTER, MONSTER2, NPC, NPC2, NPC_PET, NPC_MOUNT, GUILD]
    }
}

impl RaceTable {
    pub fn parse(bytes: &[u8]) -> Self {
        let text = decode_latin1(bytes);
        let mut table = Self::default();
        for line in text.lines() {
            let fields: Vec<String> = line.split('\t').map(|field| field.chars().filter(|character| !character.is_whitespace()).collect::<String>()).filter(|field| !field.is_empty()).collect();
            let (Some(vnum), Some(race_name)) = (fields.first().and_then(|field| field.parse::<u32>().ok()), fields.get(1)) else {
                continue;
            };
            match (vnum, fields.get(2)) {
                (0, Some(source_name)) => {
                    table.source_name_by_race_name.insert(race_name.to_lowercase(), source_name.to_lowercase());
                }
                (0, None) => {}
                (vnum, _) => {
                    table.race_name_by_vnum.insert(vnum, race_name.to_lowercase());
                }
            }
        }
        table
    }

    /// The race name of `vnum` (lowercase).
    pub fn race_name(&self, vnum: u32) -> Option<&str> {
        self.race_name_by_vnum.get(&vnum).map(String::as_str)
    }

    /// Every vnum with a race, in no particular order.
    pub fn vnums(&self) -> impl Iterator<Item = u32> + '_ {
        self.race_name_by_vnum.keys().copied()
    }

    /// Number of vnums with a race.
    pub fn len(&self) -> usize {
        self.race_name_by_vnum.len()
    }

    pub fn is_empty(&self) -> bool {
        self.race_name_by_vnum.is_empty()
    }

    /// Every place the files of `vnum`'s race may be, in the client's order; the first whose description loads is
    /// the one the client uses.
    pub fn race_file_locations(&self, vnum: u32) -> Vec<RaceFileLocation> {
        let Some(race_name) = self.race_name(vnum) else {
            return Vec::new();
        };
        if let Some(directory) = race_name.strip_prefix('#') {
            return vec![RaceFileLocation { directory: directory.to_owned(), description_file: format!("{directory}shape.msm") }];
        }
        let folder = self.source_name_by_race_name.get(race_name).map_or(race_name, String::as_str);
        let regular = race_base_directories(vnum).into_iter().map(|base| {
            let directory = format!("{base}{folder}/");
            RaceFileLocation { description_file: format!("{directory}{race_name}.msm"), directory }
        });
        let season = SEASON_DIRECTORIES.iter().map(|base| {
            let directory = format!("{base}{folder}/");
            RaceFileLocation { description_file: format!("{directory}shape.msm"), directory }
        });
        regular.chain(season).collect()
    }

    /// Candidate paths of the race description (`.msm`) of `vnum`, in the client's order.
    pub fn race_description_candidates(&self, vnum: u32) -> Vec<String> {
        self.race_file_locations(vnum).into_iter().map(|location| location.description_file).collect()
    }
}

#[cfg(test)]
#[path = "../../../../../../tests/unit/shared/assets/formats/motion/race_table.rs"]
mod tests;
