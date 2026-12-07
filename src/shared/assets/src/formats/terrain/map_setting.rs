//! The two map level text files:
//!
//! * `<map>/setting.txt`: size of the map in blocks, height scale, view radius, world position, texture set and
//!   environment. Read by `CMapOutdoor::LoadSetting` (`GameLib/MapOutdoorLoad.cpp`):
//!
//!   ```text
//!   ScriptType    MapSetting
//!   CellScale     200                      (required, ignored: the cell size is the constant 200)
//!   HeightScale   0.500000                 (world height = stored height * HeightScale)
//!   ViewRadius    128                      (must be > 0)
//!   MapSize       4 5                      (blocks along x and y, 1 ..= 256)
//!   BasePosition  409600 896000            (optional: world position of the map's corner)
//!   TextureSet    textureset\metin2_a1.txt (key required, value may be empty)
//!   Environment   cerapus4.msenv           (optional)
//!   TerrainVisible 1                       (optional, default 1)
//!   ```
//!
//! * `<map>/mapproperty.txt`: outdoor or indoor, and for copied maps the folder whose data they use. Read by
//!   `CMapBase::LoadProperty` (`GameLib/MapBase.cpp`):
//!
//!   ```text
//!   ScriptType MapProperty
//!   MapType "Outdoor"              Outdoor / Indoor / Invalid (Invalid is treated as Outdoor)
//!   ParentMapName "metin2_map_a1"  optional: read setting.txt and the blocks from this map's folder
//!   ```

use super::token_text::{KeyedTokenFile, parse_integer, parse_real};
use super::{MAXIMUM_BLOCK_COUNT, TerrainError};

/// Folder of the global environment files (`c_rstrEnvironmentRoot` in `CMapOutdoor::Load`).
pub const ENVIRONMENT_ROOT: &str = "d:/ymir work/environment/";

const SETTING_FILE: &str = "setting.txt";
const PROPERTY_FILE: &str = "mapproperty.txt";

#[derive(Debug, Clone, PartialEq)]
pub struct MapSetting {
    /// `CellScale` as written; the client ignores it and always uses [`super::CELL_SIZE`].
    pub cell_scale: i64,
    /// World units per stored height unit.
    pub height_scale: f32,
    /// `ViewRadius` (in height cells).
    pub view_radius: i64,
    /// Blocks along x.
    pub block_count_x: u16,
    /// Blocks along y.
    pub block_count_y: u16,
    /// World position (x, y) of the map's corner; (0, 0) when the file has none. Server positions are global; the
    /// client subtracts this to get map local positions.
    pub base_position: (u32, u32),
    /// `TextureSet` as written (may be empty); see [`MapSetting::texture_set_pack_path`].
    pub texture_set_name: String,
    /// `Environment` as written (an `.msenv` file name); `None` when the key is missing or empty.
    pub environment_name: Option<String>,
    /// `TerrainVisible` (default true).
    pub terrain_visible: bool,
}

impl MapSetting {
    /// Reads `setting.txt`. Fails where `LoadSetting` fails, and also when `MapSize` is outside 1 ..= 256 (the
    /// client then keeps the size of the previous map, which nothing can rely on).
    pub fn parse(data: &[u8]) -> Result<Self, TerrainError> {
        let file = KeyedTokenFile::parse(data);
        file.expect_script_type("MapSetting", SETTING_FILE)?;
        let required_first = |key: &str| file.required(key, SETTING_FILE)?.first().map(String::as_str).ok_or_else(|| TerrainError::new(format!("{SETTING_FILE}: '{key}' değeri boş")));

        let view_radius = parse_integer(required_first("viewradius")?);
        if view_radius <= 0 {
            return Err(TerrainError::new(format!("{SETTING_FILE}: ViewRadius 0'dan büyük olmalı ({view_radius})")));
        }
        let cell_scale = parse_integer(required_first("cellscale")?);
        let height_scale = parse_real(required_first("heightscale")?);
        let map_size = file.required("mapsize", SETTING_FILE)?;
        if map_size.len() < 2 {
            return Err(TerrainError::new(format!("{SETTING_FILE}: MapSize iki değer içermeli")));
        }
        let block_count = |text: &str, axis: &str| {
            let count = parse_integer(text);
            u16::try_from(count).ok().filter(|count| (1..=MAXIMUM_BLOCK_COUNT).contains(count)).ok_or_else(|| TerrainError::new(format!("{SETTING_FILE}: MapSize {axis} 1 ile {MAXIMUM_BLOCK_COUNT} arasında olmalı ({count})")))
        };
        let block_count_x = block_count(&map_size[0], "x")?;
        let block_count_y = block_count(&map_size[1], "y")?;
        let texture_set_name = file.required("textureset", SETTING_FILE)?.first().cloned().unwrap_or_default();

        // `(DWORD)atol(...)`: a negative value wraps.
        let base_position = match file.tokens("baseposition") {
            Some(values) if values.len() >= 2 => (parse_integer(&values[0]) as u32, parse_integer(&values[1]) as u32),
            _ => (0, 0),
        };
        let environment_name = file.first("environment").filter(|name| !name.is_empty()).map(str::to_owned);
        let terrain_visible = file.first("terrainvisible").is_none_or(|value| parse_integer(value) != 0);

        Ok(Self { cell_scale, height_scale, view_radius, block_count_x, block_count_y, base_position, texture_set_name, environment_name, terrain_visible })
    }

    /// Pack path of the texture set, built like `LoadSetting`: the name is used as it is when its first character is
    /// one of the letters of `"textureset"` (the client tests `find_first_of("textureset") == 0`, which is true for
    /// any name starting with t, e, x, u, r or s), otherwise `textureset\` is put in front.
    pub fn texture_set_pack_path(&self) -> String {
        let starts_with_texture_set_letter = self.texture_set_name.chars().next().is_some_and(|first| "textureset".contains(first));
        if starts_with_texture_set_letter { self.texture_set_name.clone() } else { format!("textureset\\{}", self.texture_set_name) }
    }

    /// Pack paths to try for the environment file, in order (`CMapOutdoor::Load`): the map's own copy
    /// `<map>\<name>`, then `d:/ymir work/environment/<name>`. Without a name the client uses the last two letters
    /// of the map name (`metin2_map_a1` -> `d:/ymir work/environment/a1.msenv`).
    pub fn environment_path_candidates(&self, map_name: &str) -> Vec<String> {
        match &self.environment_name {
            Some(name) => vec![format!("{map_name}\\{name}"), format!("{ENVIRONMENT_ROOT}{name}")],
            None => {
                let characters: Vec<char> = map_name.chars().collect();
                let suffix: String = characters[characters.len().saturating_sub(2)..].iter().collect();
                vec![format!("{ENVIRONMENT_ROOT}{suffix}.msenv")]
            }
        }
    }

    /// Size of the map in world units (x, y).
    pub fn world_size(&self) -> (u32, u32) {
        (u32::from(self.block_count_x) * super::BLOCK_SIZE, u32::from(self.block_count_y) * super::BLOCK_SIZE)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MapKind {
    Outdoor,
    Indoor,
    /// A `MapType` the client does not know; it keeps the map's previous kind (outdoor for a new map).
    Unknown,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MapProperty {
    pub kind: MapKind,
    /// `MapType` as written.
    pub map_type: String,
    /// For copied maps: the folder that holds the map data (`CMapBase::GetMapDataDirectory`).
    pub parent_map_name: Option<String>,
}

impl MapProperty {
    pub fn parse(data: &[u8]) -> Result<Self, TerrainError> {
        let file = KeyedTokenFile::parse(data);
        file.expect_script_type("MapProperty", PROPERTY_FILE)?;
        let map_type = file.first("maptype").ok_or_else(|| TerrainError::new(format!("{PROPERTY_FILE}: 'MapType' yok")))?.to_owned();
        let kind = match map_type.as_str() {
            "Indoor" => MapKind::Indoor,
            "Outdoor" | "Invalid" => MapKind::Outdoor,
            _ => MapKind::Unknown,
        };
        let parent_map_name = file.first("parentmapname").filter(|name| !name.is_empty()).map(str::to_owned);
        Ok(Self { kind, map_type, parent_map_name })
    }
}

#[cfg(test)]
#[path = "../../../../../../tests/unit/shared/assets/formats/terrain/map_setting.rs"]
mod tests;
