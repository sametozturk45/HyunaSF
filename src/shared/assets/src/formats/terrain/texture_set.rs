//! `textureset/<name>.txt`: the terrain textures a map paints with. The values of `tile.raw` are slots of this set.
//! Read by `CTextureSet::Load` (`PRTerrainLib/TextureSet.cpp`):
//!
//! ```text
//! TextureSet
//! TextureCount 20
//! Start Texture001
//!     "d:\ymir work\terrainmaps\field01.dds"   file
//!     5.000000                                 u scale
//!     5.000000                                 v scale
//!     0.000000                                 u offset
//!     0.000000                                 v offset
//!     0                                        splat (0 / 1)
//!     0                                        begin (height range, editor only)
//!     0                                        end
//! End Texture001
//! ```
//!
//! Slot 0 is the empty "eraser" texture; slots `1 ..= TextureCount` come from `Texture001`, `Texture002`, ...
//! (a missing block leaves its slot empty).

use super::TerrainError;
use super::tile_map::MAXIMUM_TEXTURE_COUNT;
use super::token_text::{KeyedTokenFile, parse_integer, parse_real};

const FILE_KIND: &str = "doku seti";
/// Values per `TextureNNN` block.
const TEXTURE_ENTRY_TOKEN_COUNT: usize = 8;
/// Height cells per patch side (`CTerrainImpl::PATCH_XSIZE`); a block is 8 x 8 patches.
pub const PATCH_CELL_COUNT: u32 = 16;
/// Texture coordinate per world unit of the terrain textures before their own scale
/// (`m_fTerrainTexCoordBase = 1 / (PATCH_XSIZE * CELLSCALE)`).
pub const TERRAIN_TEXTURE_COORDINATE_BASE: f32 = 1.0 / (PATCH_CELL_COUNT * super::CELL_SIZE) as f32;

#[derive(Debug, Clone, PartialEq)]
pub struct TerrainTexture {
    /// Image file as written (usually a `d:\ymir work\...` path; the packs find it case insensitively).
    pub file_name: String,
    pub u_scale: f32,
    pub v_scale: f32,
    pub u_offset: f32,
    pub v_offset: f32,
    /// `bSplat`: kept for completeness; the client's renderer does not look at it.
    pub splat: bool,
    /// Height range the world editor used for automatic painting.
    pub begin_height: u16,
    pub end_height: u16,
}

impl TerrainTexture {
    /// Texture coordinates of a point of the terrain, as the client's texture matrix computes them
    /// (`CTextureSet::SetTexture`: scale `(base * u_scale, -base * v_scale)`, translation `(u_offset, -v_offset)`,
    /// base = [`TERRAIN_TEXTURE_COORDINATE_BASE`]). `x` and `y` are the vertex position in render space (the client
    /// draws the terrain with y negated, so `y` is minus the map local y).
    pub fn texture_coordinates(&self, x: f32, y: f32) -> (f32, f32) {
        (x * TERRAIN_TEXTURE_COORDINATE_BASE * self.u_scale + self.u_offset, y * -TERRAIN_TEXTURE_COORDINATE_BASE * self.v_scale - self.v_offset)
    }
}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct TextureSet {
    /// Slot -> texture; slot 0 (eraser) and slots without a block are `None`. `slots.len()` is `TextureCount + 1`.
    pub slots: Vec<Option<TerrainTexture>>,
}

impl TextureSet {
    pub fn parse(data: &[u8]) -> Result<Self, TerrainError> {
        let file = KeyedTokenFile::parse(data);
        if !file.contains("textureset") {
            return Err(TerrainError::new(format!("{FILE_KIND}: 'TextureSet' başlığı yok")));
        }
        let count_text = file.first("texturecount").ok_or_else(|| TerrainError::new(format!("{FILE_KIND}: 'TextureCount' yok")))?;
        let count = parse_integer(count_text);
        let count = usize::try_from(count).ok().filter(|count| *count < MAXIMUM_TEXTURE_COUNT).ok_or_else(|| TerrainError::new(format!("{FILE_KIND}: TextureCount 0 ile {} arasında olmalı ({count})", MAXIMUM_TEXTURE_COUNT - 1)))?;

        let mut slots = vec![None; count + 1];
        for (slot, entry) in slots.iter_mut().enumerate().skip(1) {
            let key = format!("texture{slot:03}");
            let Some(tokens) = file.tokens(&key) else {
                continue;
            };
            if tokens.len() < TEXTURE_ENTRY_TOKEN_COUNT {
                return Err(TerrainError::new(format!("{FILE_KIND}: '{key}' {TEXTURE_ENTRY_TOKEN_COUNT} değer içermeli, {} var", tokens.len())));
            }
            *entry = Some(TerrainTexture {
                file_name: tokens[0].clone(),
                u_scale: parse_real(&tokens[1]),
                v_scale: parse_real(&tokens[2]),
                u_offset: parse_real(&tokens[3]),
                v_offset: parse_real(&tokens[4]),
                splat: parse_integer(&tokens[5]) != 0,
                // `static_cast<unsigned short>(atoi(...))`.
                begin_height: parse_integer(&tokens[6]) as u16,
                end_height: parse_integer(&tokens[7]) as u16,
            });
        }
        Ok(Self { slots })
    }

    /// The texture painted by tile value `slot`; `None` for the eraser, empty slots and values past the set (the
    /// client draws its error texture there).
    pub fn texture(&self, slot: u8) -> Option<&TerrainTexture> {
        self.slots.get(usize::from(slot)).and_then(Option::as_ref)
    }

    /// `TextureCount`.
    pub fn texture_count(&self) -> usize {
        self.slots.len().saturating_sub(1)
    }
}

#[cfg(test)]
#[path = "../../../../../../tests/unit/shared/assets/formats/terrain/texture_set.rs"]
mod tests;
