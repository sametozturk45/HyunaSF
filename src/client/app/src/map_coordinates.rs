//! The one place that says how positions on a map become positions in the drawn world.
//!
//! * **Map position**: centimetres from the map's corner; `x` grows to the east, `y` grows with the block row
//!   (to the south on the minimap). This is what the server sends (after subtracting the map's `BasePosition`) and
//!   what `TerrainMap::height_at` takes.
//! * **World position**: what the renderer draws, right-handed with Z up: `(x, -y, height)`. The old client draws
//!   the same way (`CTerrain` builds its vertices with `kPosition.y = -fY`, `CMapOutdoor` takes `|y|` when it looks a
//!   position up), and `areadata.txt` stores object positions already in this space (negative Y).
//!
//! So a map is drawn in the +X / -Y quadrant of the world, and looking along world +Y is looking "north" (toward
//! smaller map y). Everything that crosses between the two spaces goes through the functions below.

use glam::Vec3;
use hyunasf_assets::formats::terrain::BLOCK_SIZE;

/// World units along one side of a block.
pub const BLOCK_SIDE_LENGTH: f32 = BLOCK_SIZE as f32;

/// A position on a map, in centimetres from its corner.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct MapPosition {
    pub x: f32,
    pub y: f32,
}

impl MapPosition {
    pub fn new(x: f32, y: f32) -> Self {
        Self { x, y }
    }

    /// The world position at this map position and `height`.
    pub fn to_world(self, height: f32) -> Vec3 {
        Vec3::new(self.x, -self.y, height)
    }

    /// The map position under (or above) a world position.
    pub fn from_world(world_position: Vec3) -> Self {
        Self { x: world_position.x, y: -world_position.y }
    }

    /// The block this position lies in on a map of `block_count` (x, y) blocks, and the position inside that block.
    /// The far edges belong to the last block; `None` outside the map.
    pub fn locate_block(self, block_count: (u16, u16)) -> Option<(BlockCoordinates, MapPosition)> {
        let map_size = (f32::from(block_count.0) * BLOCK_SIDE_LENGTH, f32::from(block_count.1) * BLOCK_SIDE_LENGTH);
        if block_count.0 == 0 || block_count.1 == 0 || !(0.0..=map_size.0).contains(&self.x) || !(0.0..=map_size.1).contains(&self.y) {
            return None;
        }
        let block = BlockCoordinates { x: ((self.x / BLOCK_SIDE_LENGTH) as u16).min(block_count.0 - 1), y: ((self.y / BLOCK_SIDE_LENGTH) as u16).min(block_count.1 - 1) };
        Some((block, MapPosition { x: self.x - f32::from(block.x) * BLOCK_SIDE_LENGTH, y: self.y - f32::from(block.y) * BLOCK_SIDE_LENGTH }))
    }
}

/// Which block of a map: column and row.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct BlockCoordinates {
    pub x: u16,
    pub y: u16,
}

impl BlockCoordinates {
    /// Map position of the block's first corner.
    pub fn map_origin(self) -> MapPosition {
        MapPosition { x: f32::from(self.x) * BLOCK_SIDE_LENGTH, y: f32::from(self.y) * BLOCK_SIDE_LENGTH }
    }

    /// World position of the block's first corner at height zero.
    pub fn world_origin(self) -> Vec3 {
        self.map_origin().to_world(0.0)
    }
}

/// A direction given in map axes (x east, y along block rows, z up) as a world direction.
pub fn world_direction_from_map(map_direction: [f32; 3]) -> [f32; 3] {
    [map_direction[0], -map_direction[1], map_direction[2]]
}

/// The blocks to keep loaded around `center`: every block at most `radius` blocks away along either axis that
/// exists on a map of `block_count` blocks, nearest first.
pub fn blocks_around(center: BlockCoordinates, radius: u16, block_count: (u16, u16)) -> Vec<BlockCoordinates> {
    let range = |center: u16, count: u16| center.saturating_sub(radius)..=center.saturating_add(radius).min(count.saturating_sub(1));
    let mut blocks: Vec<BlockCoordinates> = range(center.y, block_count.1).flat_map(|y| range(center.x, block_count.0).map(move |x| BlockCoordinates { x, y })).collect();
    blocks.sort_by_key(|block| (block.x.abs_diff(center.x).max(block.y.abs_diff(center.y)), block.y, block.x));
    blocks
}

#[cfg(test)]
#[path = "../../../../tests/unit/client/app/map_coordinates.rs"]
mod tests;
