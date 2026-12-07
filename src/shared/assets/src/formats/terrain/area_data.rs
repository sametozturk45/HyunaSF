//! The three text files of a block that describe what stands on it (`GameLib/Area.cpp`, `MapOutdoorLoad.cpp`):
//!
//! * `areadata.txt`: placed objects (trees, buildings, effects, dungeon blocks), `CArea::__Load_LoadObject`:
//!
//!   ```text
//!   AreaDataFile
//!   Start Object000
//!       37824.226563 -49036.031250 14966.259766    position x, y, z (render space: y is minus the map local y)
//!       31326565                                   property CRC -> property/**/*.pr? (see `property`)
//!       0.000000#0.000000#98.000000                rotation yaw#pitch#roll in degrees (optional)
//!       31.000000                                  height bias, added to z (optional)
//!       1 2                                        portal ids (optional, up to 8)
//!   End Object
//!   ObjectCount 1
//!   ```
//!
//! * `areaambiencedata.txt`: placed sound sources, `CArea::__Load_LoadAmbience`:
//!
//!   ```text
//!   AreaAmbienceDataFile
//!   Start Object000
//!       36778.312500 -43421.679688 14926.419922   position x, y, z (render space)
//!       2293772607                                property CRC of an ambience property (.pra: sounds, play type)
//!       10000                                     range (world units)
//!       0.300000                                  maximum volume area percentage (optional)
//!   End Object
//!   ObjectCount 1
//!   ```
//!
//! * `areaproperty.txt`: the block's name; the client loads a block only when this file is valid
//!   (`CMapOutdoor::LoadTerrain`):
//!
//!   ```text
//!   ScriptType AreaProperty
//!   AreaName ""
//!   NumWater 2       (written by the editor, not read by the client)
//!   ```
//!
//! The client visits `Object000 .. Object<ObjectCount - 1>` and skips missing numbers. An entry with fewer values
//! than the client indexes (undefined behaviour there) is skipped here and counted in `skipped_entry_count`.
//! The kind of a placed object and its model / effect file come from the property file with the same CRC.

use super::TerrainError;
use super::token_text::{KeyedTokenFile, parse_integer, parse_real, parse_unsigned_32};

/// Portal ids per object (`PORTAL_ID_MAX_NUM`).
pub const MAXIMUM_PORTAL_IDS: usize = 8;

const OBJECT_FILE: &str = "areadata.txt";
const AMBIENCE_FILE: &str = "areaambiencedata.txt";
const AREA_PROPERTY_FILE: &str = "areaproperty.txt";

/// Rotation in degrees, applied by the client as `D3DXMatrixRotationYawPitchRoll(yaw, pitch, roll)`.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct ObjectRotation {
    pub yaw: f32,
    pub pitch: f32,
    pub roll: f32,
}

impl ObjectRotation {
    /// Reads `yaw#pitch#roll` exactly like `CArea::__Load_LoadObject`: each part through `atoi` (whole degrees,
    /// fraction dropped), and the yaw text loses its last character (`substr(0, s - 1)`; harmless for the editor's
    /// `"%f"` output, but `"15#0#0"` gives yaw 1). Without `#` the whole text is the roll.
    pub fn parse_like_client(text: &str) -> Self {
        let whole_degrees = |part: &str| parse_integer(part) as i32 as f32;
        let Some(first_separator) = text.find('#') else {
            return Self { yaw: 0.0, pitch: 0.0, roll: whole_degrees(text) };
        };
        let yaw = whole_degrees(&text[..first_separator.saturating_sub(1)]);
        let pitch_start = first_separator + 1;
        match text[pitch_start..].find('#') {
            Some(relative_separator) => {
                let second_separator = pitch_start + relative_separator;
                Self { yaw, pitch: whole_degrees(&text[pitch_start..second_separator]), roll: whole_degrees(&text[second_separator + 1..]) }
            }
            // No second `#`: `substr(npos + 1)` is the whole text again.
            None => Self { yaw, pitch: whole_degrees(&text[pitch_start..]), roll: whole_degrees(text) },
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct AreaObject {
    /// The `NNN` of `ObjectNNN`.
    pub index: u32,
    /// Position in render space (x, y, z); y is negative for positions inside the map.
    pub position: [f32; 3],
    /// CRC of the property file that says what the object is.
    pub property_crc: u32,
    pub rotation: ObjectRotation,
    /// Added to z when the object is placed.
    pub height_bias: f32,
    /// Ids of the indoor portals the object belongs to (`atoi` narrowed to a byte).
    pub portal_ids: Vec<u8>,
}

impl AreaObject {
    /// Where the client puts the object: the position with the height bias added to z.
    pub fn placed_position(&self) -> [f32; 3] {
        [self.position[0], self.position[1], self.position[2] + self.height_bias]
    }
}

/// The objects of one block, in `ObjectNNN` order.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct AreaData {
    pub objects: Vec<AreaObject>,
    /// Entries with too few values.
    pub skipped_entry_count: usize,
}

impl AreaData {
    pub fn parse(data: &[u8]) -> Result<Self, TerrainError> {
        let mut area = Self::default();
        for (index, tokens) in numbered_entries(data, "areadatafile", OBJECT_FILE)? {
            if tokens.len() < 4 {
                area.skipped_entry_count += 1;
                continue;
            }
            area.objects.push(AreaObject {
                index,
                position: position_of(&tokens),
                property_crc: parse_unsigned_32(&tokens[3]),
                rotation: tokens.get(4).map(|text| ObjectRotation::parse_like_client(text)).unwrap_or_default(),
                height_bias: tokens.get(5).map(|text| parse_real(text)).unwrap_or(0.0),
                portal_ids: tokens.iter().skip(6).take(MAXIMUM_PORTAL_IDS).map(|text| parse_integer(text) as u8).collect(),
            });
        }
        Ok(area)
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct AmbienceSource {
    /// The `NNN` of `ObjectNNN`.
    pub index: u32,
    /// Position in render space (x, y, z).
    pub position: [f32; 3],
    /// CRC of the ambience property file.
    pub property_crc: u32,
    /// Radius in world units in which the sound plays.
    pub range: u32,
    /// Part of the range (0 ..= 1) in which the sound has its full volume; 0 when the file has none.
    pub maximum_volume_area_percentage: f32,
}

/// The sound sources of one block, in `ObjectNNN` order.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct AreaAmbience {
    pub sources: Vec<AmbienceSource>,
    /// Entries with too few values.
    pub skipped_entry_count: usize,
}

impl AreaAmbience {
    pub fn parse(data: &[u8]) -> Result<Self, TerrainError> {
        let mut ambience = Self::default();
        for (index, tokens) in numbered_entries(data, "areaambiencedatafile", AMBIENCE_FILE)? {
            if tokens.len() < 5 {
                ambience.skipped_entry_count += 1;
                continue;
            }
            ambience.sources.push(AmbienceSource {
                index,
                position: position_of(&tokens),
                property_crc: parse_unsigned_32(&tokens[3]),
                range: parse_integer(&tokens[4]) as u32,
                maximum_volume_area_percentage: tokens.get(5).map(|text| parse_real(text)).unwrap_or(0.0),
            });
        }
        Ok(ambience)
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AreaProperty {
    /// `AreaName` (usually empty).
    pub area_name: String,
    /// `NumWater` when present (editor information).
    pub water_count: Option<i64>,
}

impl AreaProperty {
    pub fn parse(data: &[u8]) -> Result<Self, TerrainError> {
        let file = KeyedTokenFile::parse(data);
        file.expect_script_type("AreaProperty", AREA_PROPERTY_FILE)?;
        let area_name = file.required("areaname", AREA_PROPERTY_FILE)?.first().cloned().unwrap_or_default();
        Ok(Self { area_name, water_count: file.first("numwater").map(parse_integer) })
    }
}

/// Reads `x y z` from the first three tokens (the caller checked there are three).
fn position_of(tokens: &[String]) -> [f32; 3] {
    [parse_real(&tokens[0]), parse_real(&tokens[1]), parse_real(&tokens[2])]
}

/// The `ObjectNNN` entries of an area file, as the client visits them: the file must carry `header_key` and
/// `ObjectCount`; numbers `0 .. ObjectCount` are looked up and missing ones are skipped.
fn numbered_entries(data: &[u8], header_key: &str, file_kind: &str) -> Result<Vec<(u32, Vec<String>)>, TerrainError> {
    let file = KeyedTokenFile::parse(data);
    if !file.contains(header_key) {
        return Err(TerrainError::new(format!("{file_kind}: '{header_key}' başlığı yok")));
    }
    let count_text = file.first("objectcount").ok_or_else(|| TerrainError::new(format!("{file_kind}: 'ObjectCount' yok")))?;
    // `(DWORD)atoi(...)`.
    let count = parse_integer(count_text) as u32;
    // Instead of probing every number below the count (up to four billion), take the keys the client's
    // `"object%03d"` would produce and keep those below the count.
    let mut entries: Vec<(u32, Vec<String>)> = file
        .keys()
        .filter_map(|key| {
            let index: u32 = key.strip_prefix("object")?.parse().ok()?;
            (format!("object{index:03}") == key && index < count).then(|| (index, file.tokens(key).unwrap_or_default().to_vec()))
        })
        .collect();
    entries.sort_by_key(|(index, _)| *index);
    Ok(entries)
}

#[cfg(test)]
#[path = "../../../../../../tests/unit/shared/assets/formats/terrain/area_data.rs"]
mod tests;
