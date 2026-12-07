//! `attr.atr`: per tile attribute flags of one block (`CTerrainImpl::LoadAttrMap`, `PRTerrainLib/Terrain.cpp`).
//!
//! ```text
//! #pragma pack(1) struct SAttrMapHeader { u16 magic = 2634; u16 width = 256; u16 height = 256; }
//! u8 flags[256 * 256]        row by row, one per 1 m tile (no border, unlike tile.raw)
//! ```
//!
//! The low four bits are independent flags ([`AttributeFlags`]); the high four bits hold a number that the client
//! compares as a whole (`CTerrain::isAttrOn` with a flag of 16 or more tests `flag / 16 == value / 16`).

use super::{BLOCK_CELL_COUNT, GridFileHeader, TerrainError};

/// Tiles along one side of the attribute grid (`ATTRMAP_XSIZE`).
pub const ATTRIBUTE_SIDE: usize = BLOCK_CELL_COUNT * 2;
/// Magic number of the header.
pub const ATTRIBUTE_MAP_MAGIC: u16 = 2634;
const FILE_KIND: &str = "attr.atr";

/// The flag bits of an attribute value (`CTerrainImpl::ATTRIBUTE_*`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct AttributeFlags(pub u8);

impl AttributeFlags {
    /// Nobody may stand here (`ATTRIBUTE_BLOCK`).
    pub const BLOCK: u8 = 1 << 0;
    /// Water (`ATTRIBUTE_WATER`).
    pub const WATER: u8 = 1 << 1;
    /// No player killing (`ATTRIBUTE_BANPK`, safe zone).
    pub const BAN_PLAYER_KILLING: u8 = 1 << 2;
    /// Grass (`ATTRIBUTE_GRASS`).
    pub const GRASS: u8 = 1 << 3;

    pub fn is_blocked(self) -> bool {
        self.0 & Self::BLOCK != 0
    }

    pub fn is_water(self) -> bool {
        self.0 & Self::WATER != 0
    }

    pub fn bans_player_killing(self) -> bool {
        self.0 & Self::BAN_PLAYER_KILLING != 0
    }

    pub fn is_grass(self) -> bool {
        self.0 & Self::GRASS != 0
    }

    /// `CTerrain::isAttrOn`: a flag below 16 is a bit test; 16 and above compare the high four bits.
    pub fn is_on(self, flag: u8) -> bool {
        if flag < 16 { self.0 & flag != 0 } else { flag / 16 == self.0 / 16 }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AttributeMap {
    values: Vec<u8>,
}

impl AttributeMap {
    pub fn parse(data: &[u8]) -> Result<Self, TerrainError> {
        let values = GridFileHeader::strip(data, ATTRIBUTE_MAP_MAGIC, ATTRIBUTE_SIDE, FILE_KIND)?;
        super::expect_exact_size(values, ATTRIBUTE_SIDE * ATTRIBUTE_SIDE, FILE_KIND)?;
        Ok(Self { values: values.to_vec() })
    }

    /// A map without any attribute (what a block without `attr.atr` behaves like).
    pub fn empty() -> Self {
        Self { values: vec![0; ATTRIBUTE_SIDE * ATTRIBUTE_SIDE] }
    }

    /// Every value, row by row.
    pub fn values(&self) -> &[u8] {
        &self.values
    }

    /// The attribute of a tile (`0..256` on both axes); `None` outside.
    pub fn attribute(&self, tile_x: usize, tile_y: usize) -> Option<AttributeFlags> {
        (tile_x < ATTRIBUTE_SIDE && tile_y < ATTRIBUTE_SIDE).then(|| AttributeFlags(self.values[tile_y * ATTRIBUTE_SIDE + tile_x]))
    }
}

#[cfg(test)]
#[path = "../../../../../../tests/unit/shared/assets/formats/terrain/attribute_map.rs"]
mod tests;
