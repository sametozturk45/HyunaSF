//! Readers for the client's map (terrain) data. A map is a top level folder in the packs (`metin2_map_a1/`):
//!
//! ```text
//! <map>/setting.txt                 size in blocks, height scale, texture set, environment   -> map_setting
//! <map>/mapproperty.txt             indoor / outdoor                                         -> map_setting
//! <map>/<xxxyyy>/                   one block (128 x 128 cells of 2 m); xxxyyy = x * 1000 + y
//!     height.raw                    131 x 131 u16 heights                                    -> height_map
//!     tile.raw                      258 x 258 u8 texture numbers                             -> tile_map
//!     attr.atr                      256 x 256 u8 attribute flags (blocked, water, ...)       -> attribute_map
//!     water.wtr                     128 x 128 u8 water layer numbers + layer heights         -> water_map
//!     shadowmap.raw                 256 x 256 u16 baked shadow colours                       -> shadow_map
//!     areadata.txt                  placed objects (trees, buildings, effects)               -> area_data
//!     areaambiencedata.txt          placed sound sources                                     -> area_data
//!     areaproperty.txt              block name                                               -> area_data
//!     shadowmap.dds, minimap.dds    ordinary pictures (see `decoded_image`)
//! textureset/<name>.txt             the terrain textures a map's tile numbers refer to       -> texture_set
//! d:/ymir work/environment/*.msenv  light, fog, sky                                          -> environment
//! property/**.pr[tbead]             what a placed object's CRC stands for                    -> property
//! <map>/regen.txt, npc.txt          spawn areas (the client shows regen.txt's m / g lines)   -> spawn_area
//! <map>/town.txt                    town position (server only)                              -> town
//! ```
//!
//! Every reader is pure: bytes in, model out; nothing here touches the disk. [`map::TerrainMap`] assembles a whole
//! map through a caller supplied "read this path" function and samples height and attributes at a world position.
//!
//! Source of the formats: the client's `PRTerrainLib/Terrain.cpp`, `TextureSet.cpp` and `GameLib/MapOutdoorLoad.cpp`,
//! `AreaTerrain.cpp`, `Area.cpp`, `MapUtil.cpp`, `Property.cpp`. All binary values are little endian and the file
//! headers are packed (`#pragma pack(1)`).
//!
//! # Units and axes
//!
//! World units are centimetres. One height cell is [`CELL_SIZE`] (200) units, one block is [`BLOCK_SIZE`]
//! (25 600) units, one attribute / tile cell is [`ATTRIBUTE_CELL_SIZE`] (100) units. Map positions are relative to
//! the map's origin; `BasePosition` in `setting.txt` is where that origin lies in the game world.
//! The world is Z up: `z = raw height * HeightScale`. Game logic uses +Y growing with the block row, but the old
//! client draws everything at `(x, -y, z)` (`CTerrain` builds its vertices with `kPosition.y = -fY`) and
//! `areadata.txt` stores object positions in that drawing space, so their Y is negative.

pub mod area_data;
pub mod attribute_map;
pub mod environment;
pub mod height_map;
pub mod map;
pub mod map_setting;
pub mod property;
pub mod shadow_map;
pub mod spawn_area;
pub mod texture_set;
pub mod tile_map;
pub mod town;
pub mod water_map;

/// The text layouts moved up to [`crate::formats::token_text`] when other formats started to share them; this
/// keeps the terrain paths working.
pub use crate::formats::token_text;

#[cfg(test)]
#[path = "../../../../../../tests/unit/shared/assets/formats/terrain/real_data_tests.rs"]
mod real_data_tests;

/// Height cells along one side of a block (`CTerrainImpl::XSIZE` / `YSIZE`, `TERRAIN_SIZE`).
pub const BLOCK_CELL_COUNT: usize = 128;
/// World units along one side of a height cell (`CTerrainImpl::CELLSCALE`): 2 m.
pub const CELL_SIZE: u32 = 200;
/// World units along one side of a block (`CTerrainImpl::TERRAIN_XSIZE`).
pub const BLOCK_SIZE: u32 = BLOCK_CELL_COUNT as u32 * CELL_SIZE;
/// World units along one side of an attribute cell and of a tile (`CTerrainImpl::HALF_CELLSCALE`): 1 m.
pub const ATTRIBUTE_CELL_SIZE: u32 = CELL_SIZE / 2;
/// The most blocks a map may have along one side (`MAX_MAPSIZE`).
pub const MAXIMUM_BLOCK_COUNT: u16 = 256;

/// The pack folder name of a block: `x * 1000 + y` as six digits (`"%06u"` in `CMapOutdoor::LoadTerrain`).
pub fn block_directory_name(block_x: u16, block_y: u16) -> String {
    format!("{:06}", u32::from(block_x) * 1000 + u32::from(block_y))
}

/// The block coordinates of a block folder name (`"001004"` -> `(1, 4)`); `None` for anything but six digits.
pub fn parse_block_directory_name(name: &str) -> Option<(u16, u16)> {
    if name.len() != 6 || !name.bytes().all(|byte| byte.is_ascii_digit()) {
        return None;
    }
    let identifier: u32 = name.parse().ok()?;
    Some(((identifier / 1000) as u16, (identifier % 1000) as u16))
}

/// Why a terrain file could not be read; the crate wide [`FormatError`] under its earlier name.
pub use crate::formats::format_error::FormatError as TerrainError;

/// The first `expected` bytes of a headerless grid file. The client `memcpy`s exactly that many bytes without
/// looking at the file size (`LoadHeightMap`, `RAW_LoadTileMap`), so extra bytes at the end are ignored; a shorter
/// file is an error (the client would read past it).
fn leading_bytes<'data>(data: &'data [u8], expected: usize, file_kind: &str) -> Result<&'data [u8], TerrainError> {
    data.get(..expected).ok_or_else(|| TerrainError::new(format!("{file_kind}: {} bayt (en az {expected} gerekli)", data.len())))
}

/// Fails unless `data` holds exactly `expected` bytes.
fn expect_exact_size(data: &[u8], expected: usize, file_kind: &str) -> Result<(), TerrainError> {
    if data.len() == expected { Ok(()) } else { Err(TerrainError::new(format!("{file_kind}: {} bayt (beklenen {expected})", data.len()))) }
}

/// Reads a little endian `u16` grid.
fn little_endian_u16_values(data: &[u8]) -> Vec<u16> {
    data.as_chunks::<2>().0.iter().map(|pair| u16::from_le_bytes(*pair)).collect()
}

/// The packed `magic, width, height` header that `attr.atr` and `water.wtr` start with.
struct GridFileHeader;

impl GridFileHeader {
    const SIZE: usize = 6;

    /// Checks the header and returns the bytes after it.
    fn strip<'data>(data: &'data [u8], magic: u16, side: usize, file_kind: &str) -> Result<&'data [u8], TerrainError> {
        if data.len() < Self::SIZE {
            return Err(TerrainError::new(format!("{file_kind}: başlık eksik ({} bayt)", data.len())));
        }
        let field = |index: usize| u16::from_le_bytes([data[index * 2], data[index * 2 + 1]]);
        if field(0) != magic {
            return Err(TerrainError::new(format!("{file_kind}: sihirli sayı {} (beklenen {magic})", field(0))));
        }
        if usize::from(field(1)) != side || usize::from(field(2)) != side {
            return Err(TerrainError::new(format!("{file_kind}: boyut {}x{} (beklenen {side}x{side})", field(1), field(2))));
        }
        Ok(&data[Self::SIZE..])
    }
}

#[cfg(test)]
#[path = "../../../../../../tests/unit/shared/assets/formats/terrain/mod.rs"]
mod tests;
