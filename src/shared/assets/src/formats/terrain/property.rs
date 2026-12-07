//! `property/**/*.pr?`: what a placed object is. `areadata.txt` / `areaambiencedata.txt` name objects only by a
//! CRC; the property file carrying that CRC says whether it is a tree, building, effect, sound or dungeon block and
//! which model / effect / sound files it uses (`CProperty::ReadFromMemory`, `GameLib/Property.cpp`;
//! `PropertyTreeStringToData` and its siblings, `GameLib/MapType.cpp`):
//!
//! ```text
//! YPRT\r\n                       four character code, then CR LF
//! 31326565                       the CRC (decimal; read with atoi into a DWORD)
//! propertytype  "Building"       key, then quoted values; keys compare in lower case, the first of a key wins
//! propertyname  "house_01"
//! buildingfile  "d:/ymir work/zone/b/obj/house_01.gr2"
//! shadowflag    "1"
//! ```
//!
//! | `PropertyType` | extension | keys read by the client |
//! |---|---|---|
//! | `Tree` | `.prt` | `TreeFile` (SpeedTree `.spt`), `TreeSize`, `TreeVariance` |
//! | `Building` | `.prb` | `BuildingFile` (`.gr2`), `ShadowFlag` (optional, absent = no shadow); collision in `<model>.mdatr` |
//! | `Effect` | `.pre` | `EffectFile` (`.mse`) |
//! | `Ambience` | `.pra` | `PlayType`, `PlayInterval`, `PlayIntervalVariation`, `MaxVolumeAreaPercentage`, `AmbienceSoundVector` |
//! | `DungeonBlock` | `.prd` | `DungeonBlockFile` (`.gr2`) |

use super::TerrainError;
use super::token_text::{KeyedTokenFile, parse_integer, parse_real, parse_unsigned_32};

/// The four character code every property file starts with.
pub const PROPERTY_MAGIC: &[u8; 4] = b"YPRT";
const FILE_KIND: &str = "property";

/// What a property describes, with the values its kind needs.
#[derive(Debug, Clone, PartialEq)]
pub enum PropertyKind {
    Tree {
        tree_file: String,
        size: f32,
        variance: f32,
    },
    Building {
        building_file: String,
        casts_shadow: bool,
    },
    Effect {
        effect_file: String,
    },
    Ambience {
        play_type: String,
        play_interval: f32,
        play_interval_variation: f32,
        maximum_volume_area_percentage: f32,
        sound_files: Vec<String>,
    },
    DungeonBlock {
        dungeon_block_file: String,
    },
    /// A `PropertyType` the client does not know, or a known one missing a value the client requires.
    Unknown {
        property_type: String,
    },
}

#[derive(Debug, Clone, PartialEq)]
pub struct ObjectProperty {
    /// The CRC the area files refer to.
    pub crc: u32,
    /// `PropertyName` (editor label).
    pub name: String,
    pub kind: PropertyKind,
    file: KeyedTokenFile,
}

impl ObjectProperty {
    pub fn parse(data: &[u8]) -> Result<Self, TerrainError> {
        let rest = data.strip_prefix(PROPERTY_MAGIC.as_slice()).ok_or_else(|| TerrainError::new(format!("{FILE_KIND}: 'YPRT' imzası yok")))?;
        let rest = rest.strip_prefix(b"\r\n".as_slice()).ok_or_else(|| TerrainError::new(format!("{FILE_KIND}: imzadan sonra CR LF yok")))?;
        // The first line is the CRC alone; the keyed reader sees it as a key without values.
        let first_line_end = rest.iter().position(|&byte| byte == b'\r' || byte == b'\n').unwrap_or(rest.len());
        let crc_text = String::from_utf8_lossy(&rest[..first_line_end]);
        let crc = parse_unsigned_32(crc_text.trim());
        let file = KeyedTokenFile::parse(&rest[first_line_end..]);

        let text = |key: &str| file.first(key).map(str::to_owned);
        let property_type = text("propertytype").ok_or_else(|| TerrainError::new(format!("{FILE_KIND} {crc}: 'PropertyType' yok")))?;
        let name = text("propertyname").unwrap_or_default();
        let real = |key: &str| file.first(key).map(parse_real);
        let kind = match property_type.as_str() {
            "Tree" => match (text("treefile"), real("treesize"), real("treevariance")) {
                (Some(tree_file), Some(size), Some(variance)) => Some(PropertyKind::Tree { tree_file, size, variance }),
                _ => None,
            },
            "Building" => text("buildingfile").map(|building_file| PropertyKind::Building { building_file, casts_shadow: file.first("shadowflag").is_some_and(|flag| parse_integer(flag) != 0) }),
            "Effect" => text("effectfile").map(|effect_file| PropertyKind::Effect { effect_file }),
            "Ambience" => match (text("playtype"), real("playinterval"), real("playintervalvariation"), real("maxvolumeareapercentage"), file.tokens("ambiencesoundvector")) {
                (Some(play_type), Some(play_interval), Some(play_interval_variation), Some(maximum_volume_area_percentage), Some(sounds)) => Some(PropertyKind::Ambience { play_type, play_interval, play_interval_variation, maximum_volume_area_percentage, sound_files: sounds.to_vec() }),
                _ => None,
            },
            "DungeonBlock" => text("dungeonblockfile").map(|dungeon_block_file| PropertyKind::DungeonBlock { dungeon_block_file }),
            _ => None,
        }
        .unwrap_or(PropertyKind::Unknown { property_type });
        Ok(Self { crc, name, kind, file })
    }

    /// The values of any key (lower case), for keys this reader does not model.
    pub fn tokens(&self, key: &str) -> Option<&[String]> {
        self.file.tokens(key)
    }

    /// The collision / height file of a building or dungeon block: its model path with `.mdatr` as extension
    /// (`PropertyBuildingStringToData`, `MapType.cpp`); read with `formats::object::attribute_data`. Normalised
    /// to the pack form (lowercase, `/`).
    pub fn attribute_data_file(&self) -> Option<String> {
        let model = match &self.kind {
            PropertyKind::Building { building_file, .. } => building_file,
            PropertyKind::DungeonBlock { dungeon_block_file } => dungeon_block_file,
            _ => return None,
        };
        let model = model.replace('\\', "/").to_ascii_lowercase();
        let stem = match model.rfind('.') {
            Some(dot) if !model[dot..].contains('/') => &model[..dot],
            _ => model.as_str(),
        };
        Some(format!("{stem}.mdatr"))
    }

    /// The model or effect file the object shows, if its kind has one.
    pub fn main_file(&self) -> Option<&str> {
        match &self.kind {
            PropertyKind::Tree { tree_file, .. } => Some(tree_file),
            PropertyKind::Building { building_file, .. } => Some(building_file),
            PropertyKind::Effect { effect_file } => Some(effect_file),
            PropertyKind::DungeonBlock { dungeon_block_file } => Some(dungeon_block_file),
            PropertyKind::Ambience { .. } | PropertyKind::Unknown { .. } => None,
        }
    }
}

#[cfg(test)]
#[path = "../../../../../../tests/unit/shared/assets/formats/terrain/property.rs"]
mod tests;
