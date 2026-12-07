//! A whole outdoor map: `mapproperty.txt`, `setting.txt`, its texture set and environment, and every block, loaded
//! the way `CMapOutdoor` loads them (`GameLib/MapBase.cpp`, `MapOutdoorLoad.cpp`), plus height / attribute / water
//! lookups at a world position (`CMapOutdoor::GetTerrainHeight`, `GetAttr`, `GetWaterHeight`).
//!
//! The loader does no I/O itself: the caller passes a function that returns a file's bytes for a pack path (or
//! `None` when the file does not exist). Paths are built like the client's (`<map>/<xxxyyy>/height.raw`, ...)
//! with `/`; the pack lookup is case insensitive and accepts both slashes.
//!
//! What fails the load: a missing or broken `setting.txt` (the client stops there too). Everything else is
//! recorded in `problems` and replaced by what the client is left with: a block without a valid
//! `areaproperty.txt` is not loaded at all; a missing / broken height map is flat 0, attributes empty, no water,
//! no shadow, no objects.
//!
//! # Coordinates
//!
//! "Map position" is in world units (centimetres) from the map's corner, x to the east and y growing with the block
//! row, as the server and `CMapOutdoor::GetTerrainHeight` use them. A server (global) position minus
//! `BasePosition` is a map position ([`TerrainMap::map_position_from_global`]). The client draws at `(x, -y, z)`.

use super::area_data::{AreaAmbience, AreaData, AreaProperty};
use super::attribute_map::{AttributeFlags, AttributeMap};
use super::environment::Environment;
use super::height_map::HeightMap;
use super::map_setting::{MapKind, MapProperty, MapSetting};
use super::shadow_map::ShadowMap;
use super::spawn_area::SpawnFile;
use super::texture_set::TextureSet;
use super::tile_map::{RAW_SIDE as TILE_RAW_SIDE, TileMap};
use super::water_map::WaterMap;
use super::{ATTRIBUTE_CELL_SIZE, BLOCK_SIZE, CELL_SIZE, TerrainError, block_directory_name};

/// One block of a map: 128 x 128 height cells, 256 m on a side.
#[derive(Debug, Clone, PartialEq)]
pub struct TerrainBlock {
    pub block_x: u16,
    pub block_y: u16,
    pub area_property: AreaProperty,
    pub height_map: HeightMap,
    pub tile_map: TileMap,
    pub attribute_map: AttributeMap,
    pub water_map: WaterMap,
    pub shadow_map: ShadowMap,
    pub area_data: AreaData,
    pub area_ambience: AreaAmbience,
}

#[derive(Debug, Clone, PartialEq)]
pub struct TerrainMap {
    /// The map's folder name (`metin2_map_a1`).
    pub name: String,
    /// The folder the data comes from: the parent map's for copied maps, otherwise `name`.
    pub data_directory: String,
    /// `None` when `mapproperty.txt` is missing or broken (the map is then treated as outdoor).
    pub property: Option<MapProperty>,
    pub setting: MapSetting,
    /// `None` when the texture set is missing or broken.
    pub texture_set: Option<TextureSet>,
    /// `None` when no environment file was found or it is broken.
    pub environment: Option<Environment>,
    /// The pack path the environment was read from.
    pub environment_path: Option<String>,
    /// `<data directory>/regen.txt`, empty when missing (the client loads it with the map and stays silent when it
    /// is absent); the client shows its `m` / `g` lines as monster areas.
    pub monster_areas: SpawnFile,
    /// `block_count_x * block_count_y` entries, row by row (`index = block_y * block_count_x + block_x`).
    blocks: Vec<Option<TerrainBlock>>,
    /// What could not be read, one sentence each (`path: reason`).
    pub problems: Vec<String>,
}

/// Pack path of a block file: `<directory>/<xxxyyy>/<file>`.
pub fn block_file_path(data_directory: &str, block_x: u16, block_y: u16, file_name: &str) -> String {
    format!("{data_directory}/{}/{file_name}", block_directory_name(block_x, block_y))
}

/// Reads and parses an optional file; a missing or broken file is a problem and gives `None`.
fn read_optional<T>(read_file: &mut dyn FnMut(&str) -> Option<Vec<u8>>, path: &str, parse: impl FnOnce(&[u8]) -> Result<T, TerrainError>, problems: &mut Vec<String>) -> Option<T> {
    let Some(data) = read_file(path) else {
        problems.push(format!("{path}: dosya yok"));
        return None;
    };
    parse(&data).map_err(|error| problems.push(format!("{path}: {error}"))).ok()
}

impl TerrainBlock {
    /// Loads one block; `None` when its `areaproperty.txt` is missing or invalid (the client skips the block).
    pub fn load(read_file: &mut dyn FnMut(&str) -> Option<Vec<u8>>, data_directory: &str, block_x: u16, block_y: u16, problems: &mut Vec<String>) -> Option<Self> {
        let path = |file_name: &str| block_file_path(data_directory, block_x, block_y, file_name);
        let area_property = read_optional(read_file, &path("areaproperty.txt"), AreaProperty::parse, problems)?;
        Some(Self {
            block_x,
            block_y,
            area_property,
            height_map: read_optional(read_file, &path("height.raw"), HeightMap::parse, problems).unwrap_or_else(|| HeightMap::flat(0)),
            tile_map: read_optional(read_file, &path("tile.raw"), TileMap::parse, problems).unwrap_or_else(|| TileMap::parse(&[0; TILE_RAW_SIDE * TILE_RAW_SIDE]).expect("an all zero tile map has the right size")),
            attribute_map: read_optional(read_file, &path("attr.atr"), AttributeMap::parse, problems).unwrap_or_else(AttributeMap::empty),
            water_map: read_optional(read_file, &path("water.wtr"), WaterMap::parse, problems).unwrap_or_else(WaterMap::empty),
            shadow_map: read_optional(read_file, &path("shadowmap.raw"), ShadowMap::parse, problems).unwrap_or_else(ShadowMap::unshadowed),
            area_data: read_optional(read_file, &path("areadata.txt"), AreaData::parse, problems).unwrap_or_default(),
            area_ambience: read_optional(read_file, &path("areaambiencedata.txt"), AreaAmbience::parse, problems).unwrap_or_default(),
        })
    }
}

impl TerrainMap {
    /// Loads the map in folder `name` through `read_file`.
    pub fn load(name: &str, mut read_file: impl FnMut(&str) -> Option<Vec<u8>>) -> Result<Self, TerrainError> {
        let read_file: &mut dyn FnMut(&str) -> Option<Vec<u8>> = &mut read_file;
        let mut problems = Vec::new();
        let property = read_optional(read_file, &format!("{name}/mapproperty.txt"), MapProperty::parse, &mut problems);
        let data_directory = property.as_ref().and_then(|property| property.parent_map_name.clone()).unwrap_or_else(|| name.to_owned());

        let setting_path = format!("{data_directory}/setting.txt");
        let setting_data = read_file(&setting_path).ok_or_else(|| TerrainError::new(format!("{setting_path}: dosya yok")))?;
        let setting = MapSetting::parse(&setting_data).map_err(|error| TerrainError::new(format!("{setting_path}: {error}")))?;

        let texture_set = read_optional(read_file, &setting.texture_set_pack_path(), TextureSet::parse, &mut problems);
        let mut environment = None;
        let mut environment_path = None;
        let candidates = setting.environment_path_candidates(&data_directory);
        for (position, candidate) in candidates.iter().enumerate() {
            let Some(data) = read_file(candidate) else {
                if position + 1 == candidates.len() {
                    problems.push(format!("{}: ortam dosyası yok", candidates.join(" | ")));
                }
                continue;
            };
            match Environment::parse(&data) {
                Ok(parsed) => environment = Some(parsed),
                Err(error) => problems.push(format!("{candidate}: {error}")),
            }
            environment_path = Some(candidate.clone());
            break;
        }

        let mut blocks = Vec::with_capacity(usize::from(setting.block_count_x) * usize::from(setting.block_count_y));
        for block_y in 0..setting.block_count_y {
            for block_x in 0..setting.block_count_x {
                blocks.push(TerrainBlock::load(read_file, &data_directory, block_x, block_y, &mut problems));
            }
        }
        let monster_areas = read_file(&format!("{data_directory}/regen.txt")).map(|data| SpawnFile::parse(&data)).unwrap_or_default();
        Ok(Self { name: name.to_owned(), data_directory, property, setting, texture_set, environment, environment_path, monster_areas, blocks, problems })
    }

    pub fn kind(&self) -> MapKind {
        self.property.as_ref().map_or(MapKind::Outdoor, |property| property.kind)
    }

    /// The block at block coordinates, if it was loaded.
    pub fn block(&self, block_x: u16, block_y: u16) -> Option<&TerrainBlock> {
        if block_x >= self.setting.block_count_x || block_y >= self.setting.block_count_y {
            return None;
        }
        self.blocks[usize::from(block_y) * usize::from(self.setting.block_count_x) + usize::from(block_x)].as_ref()
    }

    /// Every loaded block.
    pub fn blocks(&self) -> impl Iterator<Item = &TerrainBlock> {
        self.blocks.iter().flatten()
    }

    /// Number of block slots that have no block (no valid `areaproperty.txt`).
    pub fn missing_block_count(&self) -> usize {
        self.blocks.iter().filter(|block| block.is_none()).count()
    }

    /// A server (global) position as a map position (minus `BasePosition`).
    pub fn map_position_from_global(&self, global_x: f32, global_y: f32) -> (f32, f32) {
        (global_x - self.setting.base_position.0 as f32, global_y - self.setting.base_position.1 as f32)
    }

    /// The block holding a map position and the position inside it. The far edge of the map belongs to the last
    /// block, so every position in `0..=world size` has a block.
    fn locate(&self, map_x: f32, map_y: f32) -> Option<(&TerrainBlock, f32, f32)> {
        let (world_x, world_y) = self.setting.world_size();
        if !(0.0..=world_x as f32).contains(&map_x) || !(0.0..=world_y as f32).contains(&map_y) {
            return None;
        }
        let block_size = BLOCK_SIZE as f32;
        let block_x = ((map_x / block_size) as u16).min(self.setting.block_count_x - 1);
        let block_y = ((map_y / block_size) as u16).min(self.setting.block_count_y - 1);
        let block = self.block(block_x, block_y)?;
        Some((block, map_x - f32::from(block_x) * block_size, map_y - f32::from(block_y) * block_size))
    }

    /// Terrain height (world z) at a map position: the two triangle surface of `CTerrain::GetHeight` times the
    /// height scale. `None` outside the map or on a missing block (the client returns 0 there).
    pub fn height_at(&self, map_x: f32, map_y: f32) -> Option<f32> {
        let (block, local_x, local_y) = self.locate(map_x, map_y)?;
        Some(block.height_map.sample_raw_height(local_x, local_y)? * self.setting.height_scale)
    }

    /// Attribute flags of the 1 m tile under a map position (`CMapOutdoor::GetAttr`).
    pub fn attribute_at(&self, map_x: f32, map_y: f32) -> Option<AttributeFlags> {
        let (block, local_x, local_y) = self.locate(map_x, map_y)?;
        let tile = |local: f32| (local / ATTRIBUTE_CELL_SIZE as f32) as usize;
        let side = super::attribute_map::ATTRIBUTE_SIDE - 1;
        block.attribute_map.attribute(tile(local_x).min(side), tile(local_y).min(side))
    }

    /// Water surface height (world z) at a map position, `None` where there is no water.
    ///
    /// Decision: the water grid has one cell per 2 m height cell, so the cell is `local / 200`. (The client's
    /// `CMapOutdoor::GetWaterHeight` divides by `WATERMAP_XSIZE` (128) instead, which reads the wrong cell; nothing
    /// in the game calls it.)
    pub fn water_height_at(&self, map_x: f32, map_y: f32) -> Option<f32> {
        let (block, local_x, local_y) = self.locate(map_x, map_y)?;
        let cell = |local: f32| ((local / CELL_SIZE as f32) as usize).min(super::water_map::WATER_SIDE - 1);
        Some(block.water_map.raw_height(cell(local_x), cell(local_y))? as f32 * self.setting.height_scale)
    }
}

#[cfg(test)]
#[path = "../../../../../../tests/unit/shared/assets/formats/terrain/map.rs"]
mod tests;
