//! Which map a place of the game world is on. The server speaks in one big coordinate space (centimetres); every
//! map covers a rectangle of it. The client learns the rectangles from `atlasinfo.txt` at the pack root, one map per
//! line: `name base_x base_y width_in_blocks height_in_blocks` (`CPythonBackground::RegisterMapInfo`).

use glam::Vec2;
use hyunasf_assets::formats::latin1::decode_latin1;
use hyunasf_assets::formats::terrain::BLOCK_SIZE;

use crate::map_coordinates::MapPosition;

/// Pack path of the map list.
pub const ATLAS_FILE: &str = "atlasinfo.txt";

/// One map's rectangle in the game world.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AtlasEntry {
    /// The map's folder in the packs.
    pub name: String,
    /// World position of the map's corner.
    pub base_x: i32,
    pub base_y: i32,
    pub block_count_x: u16,
    pub block_count_y: u16,
}

impl AtlasEntry {
    pub fn base(&self) -> Vec2 {
        Vec2::new(self.base_x as f32, self.base_y as f32)
    }

    fn size(&self) -> Vec2 {
        Vec2::new(f32::from(self.block_count_x), f32::from(self.block_count_y)) * BLOCK_SIZE as f32
    }

    /// Whether the game world position `position` lies on this map.
    pub fn contains(&self, position: Vec2) -> bool {
        let local = position - self.base();
        let size = self.size();
        local.x >= 0.0 && local.y >= 0.0 && local.x < size.x && local.y < size.y
    }

    /// A game world position as a position on this map.
    pub fn to_map_position(&self, position: Vec2) -> MapPosition {
        let local = position - self.base();
        MapPosition::new(local.x, local.y)
    }

    /// A position on this map as a game world position.
    pub fn to_world_position(&self, position: MapPosition) -> Vec2 {
        self.base() + Vec2::new(position.x, position.y)
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct MapAtlas {
    entries: Vec<AtlasEntry>,
}

impl MapAtlas {
    /// Reads the list; lines that do not have a name and four numbers are skipped.
    pub fn parse(bytes: &[u8]) -> Self {
        let entries = decode_latin1(bytes)
            .lines()
            .filter_map(|line| {
                let mut fields = line.split_whitespace();
                let name = fields.next()?.to_lowercase();
                let mut number = || fields.next()?.parse::<i64>().ok();
                let (base_x, base_y, block_count_x, block_count_y) = (number()?, number()?, number()?, number()?);
                Some(AtlasEntry { name, base_x: i32::try_from(base_x).ok()?, base_y: i32::try_from(base_y).ok()?, block_count_x: u16::try_from(block_count_x).ok()?, block_count_y: u16::try_from(block_count_y).ok()? })
            })
            .collect();
        Self { entries }
    }

    pub fn entries(&self) -> &[AtlasEntry] {
        &self.entries
    }

    /// The map a game world position is on. Rectangles of instanced maps can overlap; the first listed wins.
    pub fn locate(&self, position: Vec2) -> Option<&AtlasEntry> {
        self.entries.iter().find(|entry| entry.contains(position))
    }
}

#[cfg(test)]
#[path = "../../../../../tests/unit/client/app/game/atlas.rs"]
mod tests;
