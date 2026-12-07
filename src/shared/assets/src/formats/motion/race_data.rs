//! `.msm` race descriptions (`ScriptType RaceDataScript`): a character's base model, its armour / costume shapes,
//! hair styles, smoke effects and the things hung on its bones (collision spheres, effects). Port of
//! `CRaceData::LoadRaceData` (`GameLib/RaceDataFile.cpp`, with `ENABLE_SKIN_EXTENDED`).
//!
//! ```text
//! ScriptType          RaceDataScript
//! BaseModelFileName   "d:/ymir work/pc/warrior/warrior_novice.GR2"
//! MotionListFileName  "motlist.txt"            (optional; NPC / monster motion list beside the .msm)
//! SmokeFileName       0 "smoke.mse" ...        (pairs: smoke slot 0..3, effect)
//! Group ShapeData     { PathName "d:/ymir work/pc/warrior/"  ShapeDataCount 30
//!                       Group ShapeData00 { ShapeIndex 0  Model "warrior_novice.gr2"
//!                                           SourceSkin "a.dds"  TargetSkin "b.dds"  [SourceSkin2..9 / TargetSkin2..9] } }
//! Group HairData      { PathName ...  HairDataCount 999  Group HairData00 { HairIndex 0  Model  SourceSkin  TargetSkin } }
//! Group AttachingData { AttachingDataCount 1  Group AttachingData00 { ... } }    see `attack_data`
//! ```
//!
//! The client never checks `ScriptType`. Other `.msm` kinds in the packs are not race descriptions:
//! `ItemDataScript` (2271 files under `item/`: icon + drop model) is read by no client code (items come from
//! `item_list.txt`), and the single `ObjectDataScript` (`npc/tombstone/tombstone.msm`) neither.

use super::super::format_error::FormatError;
use super::super::token_text::TokenGroup;
use super::attack_data::AttachingData;

const FILE_KIND: &str = "msm";

/// Smoke effect slots (`CRaceData::SMOKE_NUM`).
pub const SMOKE_SLOT_COUNT: usize = 4;
/// The motion list name when the file names none (`CRaceData` constructor).
pub const DEFAULT_MOTION_LIST_FILE_NAME: &str = "motlist.txt";

/// A texture replacement: wherever the model uses `source`, draw `target` instead.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SkinReplacement {
    pub source: String,
    pub target: String,
}

/// One body shape (armour / costume look) of the race (`SetShapeModel` + `AppendShapeSkin`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Shape {
    pub index: u32,
    /// Full model path (`PathName` + `Model`, or `Local_Model` as is).
    pub model_file: String,
    /// In the order the client appends them.
    pub skins: Vec<SkinReplacement>,
}

/// One hair style (`SetHairSkin`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Hair {
    pub index: u32,
    pub model_file: String,
    pub skin: SkinReplacement,
}

/// A whole race description (`CRaceData` after `LoadRaceData`).
#[derive(Debug, Clone, PartialEq, Default)]
pub struct RaceData {
    pub base_model_file: Option<String>,
    /// SpeedTree file of tree like monsters (`TreeFileName`); unused by the packs' races but read by the client.
    pub tree_file: Option<String>,
    pub attribute_file: Option<String>,
    pub smoke_bone_name: Option<String>,
    /// The motion list beside the `.msm` (`MotionListFileName`, default `motlist.txt`).
    pub motion_list_file_name: String,
    /// Smoke effect per slot (`SmokeFileName`).
    pub smoke_effects: Vec<(usize, String)>,
    pub shapes: Vec<Shape>,
    pub hairs: Vec<Hair>,
    pub attaching_data: Vec<AttachingData>,
}

impl RaceData {
    /// Reads a race description. Fails where `LoadRaceData` fails: unbalanced groups, a broken `SmokeFileName`
    /// list or a broken `AttachingData` group. Broken shape / hair entries are skipped like the client skips them.
    pub fn parse(data: &[u8]) -> Result<Self, FormatError> {
        Self::from_group(&TokenGroup::parse(data)?)
    }

    pub fn from_group(top: &TokenGroup) -> Result<Self, FormatError> {
        let text = |key: &str| top.text(key).map(str::to_owned);
        let mut race = Self {
            base_model_file: text("basemodelfilename"),
            tree_file: text("treefilename").map(|path| path.replace('\\', "/").to_ascii_lowercase()),
            attribute_file: text("attributefilename"),
            smoke_bone_name: text("smokebonename"),
            motion_list_file_name: text("motionlistfilename").unwrap_or_else(|| DEFAULT_MOTION_LIST_FILE_NAME.to_owned()),
            ..Self::default()
        };
        if let Some(tokens) = top.tokens("smokefilename") {
            if tokens.len() % 2 != 0 {
                return Err(FormatError::new(format!("{FILE_KIND}: SmokeFileName {} değer (çift sayı olmalı)", tokens.len())));
            }
            for pair in tokens.as_chunks::<2>().0 {
                let slot = super::super::token_text::parse_integer(&pair[0]);
                if !(0..SMOKE_SLOT_COUNT as i64).contains(&slot) {
                    return Err(FormatError::new(format!("{FILE_KIND}: SmokeFileName yuvası {slot} (0..{SMOKE_SLOT_COUNT})")));
                }
                race.smoke_effects.push((slot as usize, pair[1].clone()));
            }
        }
        if let Some(group) = top.child("shapedata") {
            race.shapes = Self::read_shapes(group);
        }
        if let Some(group) = top.child("hairdata") {
            race.hairs = Self::read_hairs(group);
        }
        if let Some(group) = top.child("attachingdata") {
            race.attaching_data = AttachingData::read_all(group, FILE_KIND)?;
        }
        Ok(race)
    }

    /// The `ShapeData` entries. `SpecialPath` replaces `PathName` for that entry and every later one (the client
    /// reuses one variable). Entries without `ShapeIndex` or a model are skipped.
    fn read_shapes(group: &TokenGroup) -> Vec<Shape> {
        let (Some(mut path_name), Some(count)) = (group.text("pathname").map(str::to_owned), group.unsigned("shapedatacount")) else {
            return Vec::new();
        };
        let mut shapes = Vec::new();
        for index in 0..count as usize {
            let Some(entry) = group.numbered_child("shapedata", index) else {
                continue;
            };
            if let Some(special) = entry.text("specialpath") {
                path_name = special.to_owned();
            }
            let Some(shape_index) = entry.unsigned("shapeindex") else {
                continue;
            };
            let model_file = match (entry.text("model"), entry.text("local_model")) {
                (Some(model), _) => format!("{path_name}{model}"),
                (None, Some(local_model)) => local_model.to_owned(),
                (None, None) => continue,
            };
            let mut skins = Vec::new();
            let mut push = |source_key: &str, target_key: &str, prefix: &str| {
                if let (Some(source), Some(target)) = (entry.text(source_key), entry.text(target_key)) {
                    skins.push(SkinReplacement { source: format!("{prefix}{source}"), target: format!("{prefix}{target}") });
                }
            };
            push("local_sourceskin", "local_targetskin", "");
            // `Local_SourceSkin2..9` are skipped: the client passes the key names instead of the values (a bug), so
            // they never replace anything.
            push("sourceskin", "targetskin", &path_name);
            for number in 2..=9 {
                push(&format!("sourceskin{number}"), &format!("targetskin{number}"), &path_name);
            }
            shapes.push(Shape { index: shape_index, model_file, skins });
        }
        shapes
    }

    /// The `HairData` entries; `Local_Model` / `Local_SourceSkin` / `Local_TargetSkin` replace the path based ones.
    fn read_hairs(group: &TokenGroup) -> Vec<Hair> {
        let (Some(mut path_name), Some(count)) = (group.text("pathname").map(str::to_owned), group.unsigned("hairdatacount")) else {
            return Vec::new();
        };
        let mut hairs: Vec<Hair> = Vec::new();
        for index in 0..count as usize {
            let Some(entry) = group.numbered_child("hairdata", index) else {
                continue;
            };
            if let Some(special) = entry.text("specialpath") {
                path_name = special.to_owned();
            }
            let Some(hair_index) = entry.unsigned("hairindex") else {
                continue;
            };
            let triple = |model: &str, source: &str, target: &str, prefix: &str| match (entry.text(model), entry.text(source), entry.text(target)) {
                (Some(model), Some(source), Some(target)) => Some(Hair { index: hair_index, model_file: format!("{prefix}{model}"), skin: SkinReplacement { source: format!("{prefix}{source}"), target: format!("{prefix}{target}") } }),
                _ => None,
            };
            for hair in [triple("model", "sourceskin", "targetskin", &path_name), triple("local_model", "local_sourceskin", "local_targetskin", "")].into_iter().flatten() {
                match hairs.iter_mut().find(|existing| existing.index == hair.index) {
                    Some(existing) => *existing = hair,
                    None => hairs.push(hair),
                }
            }
        }
        hairs
    }

    pub fn shape(&self, index: u32) -> Option<&Shape> {
        self.shapes.iter().rev().find(|shape| shape.index == index)
    }

    pub fn hair(&self, index: u32) -> Option<&Hair> {
        self.hairs.iter().find(|hair| hair.index == index)
    }
}

#[cfg(test)]
#[path = "../../../../../../tests/unit/shared/assets/formats/motion/race_data.rs"]
mod tests;
