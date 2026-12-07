//! `tile.raw`: which terrain texture covers each tile of one block. No header: 258 x 258 `u8`, row by row
//! (`CTerrainImpl::RAW_LoadTileMap`, `m_abyTileMap`).
//!
//! A block has 256 x 256 tiles (two per height cell, 1 m each); the file adds one more row / column on every side
//! (the neighbouring blocks' edge) so blending needs no neighbours. A value is a texture number of the map's
//! texture set (see `texture_set`): 1 is the first texture, 0 is "nothing" (the editor's eraser). Like the
//! client, only the first 258 * 258 bytes are used; a longer file is accepted.
//!
//! # How the textures blend
//!
//! The file stores no blend weights; the client derives one alpha mask per texture (`CTerrain::RAW_GenerateSplat`):
//! texture `n` is opaque on its own tiles and also on every tile of a higher numbered texture that touches one of
//! its tiles (8 neighbours); the mask is then blurred while it is shrunk from 258 x 258 to 256 x 256
//! (`CTerrain::AddTexture32`). Textures are drawn in rising number order, each through its mask, so a lower
//! numbered texture spreads one tile under the higher numbered ones around it and the blur makes the soft edge.
//! [`TileMap::splat_alpha`] and [`TileMap::splat_alpha_texture`] reproduce the two steps.

use super::{BLOCK_CELL_COUNT, TerrainError, leading_bytes};

/// Tiles along one side of a block (`TILEMAP_XSIZE`).
pub const TILE_SIDE: usize = BLOCK_CELL_COUNT * 2;
/// Values along one side of the file (`TILEMAP_RAW_XSIZE`).
pub const RAW_SIDE: usize = TILE_SIDE + 2;
/// Texels along one side of a finished alpha mask.
pub const ALPHA_TEXTURE_SIDE: usize = TILE_SIDE;
/// Texture numbers a tile can hold (`MAXTERRAINTEXTURES`).
pub const MAXIMUM_TEXTURE_COUNT: usize = 256;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TileMap {
    /// `RAW_SIDE * RAW_SIDE` texture numbers, row by row, border included.
    raw_values: Vec<u8>,
}

impl TileMap {
    pub fn parse(data: &[u8]) -> Result<Self, TerrainError> {
        Ok(Self { raw_values: leading_bytes(data, RAW_SIDE * RAW_SIDE, "tile.raw")?.to_vec() })
    }

    /// Every value of the file, row by row, border included ([`RAW_SIDE`] per row).
    pub fn raw_values(&self) -> &[u8] {
        &self.raw_values
    }

    /// The texture number of a tile of the block (`0..256` on both axes).
    pub fn texture_number(&self, tile_x: usize, tile_y: usize) -> Option<u8> {
        if tile_x >= TILE_SIDE || tile_y >= TILE_SIDE {
            return None;
        }
        Some(self.raw_values[(tile_y + 1) * RAW_SIDE + tile_x + 1])
    }

    /// How many values of the file (border included) hold each texture number (`TTerrainSplatPatch::TileCount`).
    /// A texture with a count of 0 needs no mask and no draw call.
    pub fn texture_usage(&self) -> [u32; MAXIMUM_TEXTURE_COUNT] {
        let mut counts = [0; MAXIMUM_TEXTURE_COUNT];
        for &value in &self.raw_values {
            counts[usize::from(value)] += 1;
        }
        counts
    }

    /// The unblurred mask of one texture: `RAW_SIDE * RAW_SIDE` values of 0 or 255.
    pub fn splat_alpha(&self, texture_number: u8) -> Vec<u8> {
        let value_at = |x: usize, y: usize| self.raw_values[y * RAW_SIDE + x];
        let touches_texture = |x: usize, y: usize| {
            let rows = y.saturating_sub(1)..=(y + 1).min(RAW_SIDE - 1);
            rows.flat_map(|near_y| (x.saturating_sub(1)..=(x + 1).min(RAW_SIDE - 1)).map(move |near_x| (near_x, near_y))).any(|(near_x, near_y)| value_at(near_x, near_y) == texture_number)
        };
        (0..RAW_SIDE * RAW_SIDE)
            .map(|index| {
                let (x, y) = (index % RAW_SIDE, index / RAW_SIDE);
                let value = value_at(x, y);
                let opaque = value == texture_number || (value > texture_number && touches_texture(x, y));
                if opaque { u8::MAX } else { 0 }
            })
            .collect()
    }

    /// The finished mask of one texture, as the client uploads it: [`ALPHA_TEXTURE_SIDE`] squared values, each the
    /// mean of a mask value and the average of its 8 neighbours. Texel `(x, y)` is centred on tile `(x, y)`.
    pub fn splat_alpha_texture(&self, texture_number: u8) -> Vec<u8> {
        let mask = self.splat_alpha(texture_number);
        let mask_at = |x: usize, y: usize| u32::from(mask[y * RAW_SIDE + x]);
        (0..ALPHA_TEXTURE_SIDE * ALPHA_TEXTURE_SIDE)
            .map(|index| {
                let (x, y) = (index % ALPHA_TEXTURE_SIDE, index / ALPHA_TEXTURE_SIDE);
                let centre = mask_at(x + 1, y + 1);
                let square: u32 = (y..y + 3).flat_map(|near_y| (x..x + 3).map(move |near_x| (near_x, near_y))).map(|(near_x, near_y)| mask_at(near_x, near_y)).sum();
                ((((square - centre) >> 3) + centre) >> 1) as u8
            })
            .collect()
    }
}

#[cfg(test)]
#[path = "../../../../../../tests/unit/shared/assets/formats/terrain/tile_map.rs"]
mod tests;
