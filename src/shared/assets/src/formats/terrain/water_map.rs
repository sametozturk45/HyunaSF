//! `water.wtr`: where a block has water and how high it stands (`CTerrainImpl::LoadWaterMapFile`,
//! `PRTerrainLib/Terrain.cpp`).
//!
//! ```text
//! #pragma pack(1) struct SWaterMapHeader { u16 magic = 5426; u16 width = 128; u16 height = 128; u8 layer_count; }
//! u8  layer[128 * 128]        one per height cell, row by row; 255 = no water, otherwise an index into the heights
//! i32 height[layer_count]     raw heights (same unit as height.raw); some files store u16 instead
//! ```
//!
//! The client accepts both height widths: when the rest of the file is exactly `16384 + 2 * layer_count` bytes the
//! heights are `u16`, otherwise they must be `i32` (`long`). A height of -1 means "this layer has no surface".
//! World water height = raw height * the map's `HeightScale` (the same scale as the terrain; the client's
//! `GetWaterHeight(x, y)` divides by 2, which is that scale for every map in the game).

use super::{BLOCK_CELL_COUNT, CELL_SIZE, GridFileHeader, TerrainError};

/// Cells along one side of the water grid (`WATERMAP_XSIZE`), one per height cell.
pub const WATER_SIDE: usize = BLOCK_CELL_COUNT;
/// Magic number of the header.
pub const WATER_MAP_MAGIC: u16 = 5426;
/// Layer value of a cell without water.
pub const NO_WATER: u8 = 0xFF;
/// Texture coordinate per world unit of the water texture (`m_fWaterTexCoordBase = 1 / (CELLSCALE * 4)`).
pub const WATER_TEXTURE_COORDINATE_BASE: f32 = 1.0 / (CELL_SIZE * 4) as f32;
const FILE_KIND: &str = "water.wtr";

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WaterMap {
    layers: Vec<u8>,
    /// Raw height of each layer; -1 for a layer without surface.
    pub layer_heights: Vec<i32>,
}

impl WaterMap {
    pub fn parse(data: &[u8]) -> Result<Self, TerrainError> {
        let rest = GridFileHeader::strip(data, WATER_MAP_MAGIC, WATER_SIDE, FILE_KIND)?;
        let (&layer_count, rest) = rest.split_first().ok_or_else(|| TerrainError::new(format!("{FILE_KIND}: katman sayısı eksik")))?;
        let layer_count = usize::from(layer_count);
        let grid_size = WATER_SIDE * WATER_SIDE;
        let layer_heights = if rest.len() == grid_size + 2 * layer_count {
            rest[grid_size..].as_chunks::<2>().0.iter().map(|pair| i32::from(u16::from_le_bytes(*pair))).collect()
        } else if rest.len() == grid_size + 4 * layer_count {
            rest[grid_size..].as_chunks::<4>().0.iter().map(|quad| i32::from_le_bytes(*quad)).collect()
        } else {
            return Err(TerrainError::new(format!("{FILE_KIND}: {} bayt veri (beklenen {} ya da {})", rest.len(), grid_size + 4 * layer_count, grid_size + 2 * layer_count)));
        };
        Ok(Self { layers: rest[..grid_size].to_vec(), layer_heights })
    }

    /// A block without water.
    pub fn empty() -> Self {
        Self { layers: vec![NO_WATER; WATER_SIDE * WATER_SIDE], layer_heights: Vec::new() }
    }

    /// Every layer value, row by row.
    pub fn layers(&self) -> &[u8] {
        &self.layers
    }

    /// The layer number of a cell (`0..128`), `None` outside the grid or where there is no water.
    pub fn layer(&self, cell_x: usize, cell_y: usize) -> Option<u8> {
        if cell_x >= WATER_SIDE || cell_y >= WATER_SIDE {
            return None;
        }
        Some(self.layers[cell_y * WATER_SIDE + cell_x]).filter(|&layer| layer != NO_WATER)
    }

    /// The raw water height of a cell: `None` without water, for an unknown layer, or for a layer of height -1
    /// (the cases in which `CTerrain` draws no water).
    pub fn raw_height(&self, cell_x: usize, cell_y: usize) -> Option<i32> {
        let height = *self.layer_heights.get(usize::from(self.layer(cell_x, cell_y)?))?;
        (height != -1).then_some(height)
    }

    /// True when some cell has a drawable water surface.
    pub fn has_water(&self) -> bool {
        (0..WATER_SIDE * WATER_SIDE).any(|index| self.raw_height(index % WATER_SIDE, index / WATER_SIDE).is_some())
    }
}

#[cfg(test)]
#[path = "../../../../../../tests/unit/shared/assets/formats/terrain/water_map.rs"]
mod tests;
