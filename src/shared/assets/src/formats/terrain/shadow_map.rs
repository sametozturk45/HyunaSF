//! `shadowmap.raw`: the baked shadow of one block, 256 x 256 little endian `u16`, no header
//! (`CTerrain::LoadShadowMap`, `GameLib/AreaTerrain.cpp`). Each value is a 5-5-5 colour: bits 0..5 blue,
//! 5..10 green, 10..15 red. The client reads it back with `CTerrainImpl::GetShadowMapColor` (to darken characters
//! standing in shadow); the terrain itself is darkened with the companion picture `shadowmap.dds`.

use super::{BLOCK_CELL_COUNT, BLOCK_SIZE, TerrainError, expect_exact_size, little_endian_u16_values};

/// Values along one side (`SHADOWMAP_XSIZE`).
pub const SHADOW_SIDE: usize = BLOCK_CELL_COUNT * 2;
const FILE_KIND: &str = "shadowmap.raw";

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ShadowMap {
    values: Vec<u16>,
}

impl ShadowMap {
    pub fn parse(data: &[u8]) -> Result<Self, TerrainError> {
        expect_exact_size(data, SHADOW_SIDE * SHADOW_SIDE * 2, FILE_KIND)?;
        Ok(Self { values: little_endian_u16_values(data) })
    }

    /// No shadow anywhere (`memset(m_awShadowMap, 0xFFFF, ...)`, what the client keeps when the file is missing).
    pub fn unshadowed() -> Self {
        Self { values: vec![u16::MAX; SHADOW_SIDE * SHADOW_SIDE] }
    }

    /// Every value, row by row.
    pub fn values(&self) -> &[u16] {
        &self.values
    }

    /// The 8 bit (red, green, blue) colour of a value (each 5 bit channel shifted left by 3).
    pub fn colour_of(value: u16) -> [u8; 3] {
        let channel = |shift: u16| (((value >> shift) & 0x1F) << 3) as u8;
        [channel(10), channel(5), channel(0)]
    }

    /// The shadow colour at a position inside the block in world units from its corner, like
    /// `CTerrainImpl::GetShadowMapColor` (nearest value, the block's extent maps onto `0..255`). White outside.
    pub fn colour_at(&self, local_x: f32, local_y: f32) -> [u8; 3] {
        let block_size = BLOCK_SIZE as f32;
        if !(0.0..block_size).contains(&local_x) || !(0.0..block_size).contains(&local_y) {
            return [u8::MAX; 3];
        }
        let scale = (SHADOW_SIDE - 1) as f32 / block_size;
        // `PR_FLOAT_TO_INT` rounds to nearest.
        let index = |coordinate: f32| ((coordinate * scale).round() as usize).min(SHADOW_SIDE - 1);
        Self::colour_of(self.values[index(local_y) * SHADOW_SIDE + index(local_x)])
    }
}

#[cfg(test)]
#[path = "../../../../../../tests/unit/shared/assets/formats/terrain/shadow_map.rs"]
mod tests;
