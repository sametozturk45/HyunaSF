//! Where tufts of grass stand on a map and what they look like. Pure: the ground is a function the caller gives.
//!
//! The old client (`CMapOutdoor::RenderGrass`) throws sixty thousand places at random into a circle of 80 metres
//! around the character when it enters a map and keeps those on ground marked as grass; for every further 80 metres
//! it walks it throws more into the ring around that. Here the map has a fixed field instead, as thick as the old
//! client's first circle: it is divided into cells, and the places of a cell depend on the cell alone. So the grass is
//! the same whenever one comes back, does not get thinner on the way, and only the cells nearby need memory.

use std::ops::Range;

use glam::Vec3;

use crate::game::particle_effect::EffectRandom;
use crate::map_coordinates::{BLOCK_SIDE_LENGTH, MapPosition};

/// The maps with grass (`PythonBackground::RenderGrassHelper`).
const GRASS_MAPS: [&str; 5] = ["metin2_map_a1", "metin2_map_b1", "metin2_map_c1", "wasteland", "map_n_threeway"];

/// Cells along one side of a map block: a cell never lies on two blocks.
const CELLS_PER_BLOCK_SIDE: u16 = 8;
/// World units along one side of a cell.
pub const GRASS_CELL_SIDE_LENGTH: f32 = BLOCK_SIDE_LENGTH / CELLS_PER_BLOCK_SIDE as f32;
/// Places tried per square centimetre: sixty thousand in a circle of 80 metres.
const PLACES_PER_AREA: f32 = 60_000.0 / (std::f32::consts::PI * 8_000.0 * 8_000.0);
/// How deep a tuft is set into the ground, in centimetres; about one of [`DEEPER_TUFT_CHANCE`] is set up to half as
/// deep again, which makes it look smaller.
const TUFT_DEPTH: f32 = 75.0;
const DEEPER_TUFT_CHANCE: usize = 70;
const DEEPER_TUFT_SHARE: f32 = 0.5;

/// The pictures of the tufts, in the order of [`GrassCellField::ranges`]. They lie between the sounds.
pub const GRASS_PICTURE_COUNT: usize = 4;
pub const GRASS_PICTURE_PATHS: [&str; GRASS_PICTURE_COUNT] = ["sound/grass/grains2.dds", "sound/grass/grains1.dds", "sound/grass/grass_map1_1.dds", "sound/grass/grass_map1_2.dds"];
const MOST_GRAINS: usize = 0;
const FEW_GRAINS: usize = 1;
const BROAD_GRASS: usize = 2;
const THIN_GRASS: usize = 3;

/// Whether grass is drawn on the map called `map_name`.
pub fn has_grass(map_name: &str) -> bool {
    GRASS_MAPS.contains(&map_name)
}

/// The picture of the tuft at `position`: `GetGrassTextureForInstance` with grass type 1, the one the game's settings
/// file (`metin2.cfg`) comes with.
fn picture_at(position: Vec3) -> usize {
    let number = (position.x + position.y + position.z) as i64;
    match number {
        _ if number % 20 == 0 => FEW_GRAINS,
        _ if number % 15 == 0 => BROAD_GRASS,
        _ if number % 10 == 0 => THIN_GRASS,
        _ => MOST_GRAINS,
    }
}

/// A square of the field: column and row over the whole map.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct GrassCell {
    pub x: u16,
    pub y: u16,
}

impl GrassCell {
    fn origin(self) -> MapPosition {
        MapPosition::new(f32::from(self.x) * GRASS_CELL_SIDE_LENGTH, f32::from(self.y) * GRASS_CELL_SIDE_LENGTH)
    }

    /// The middle of the cell, which lies on the block the whole cell lies on.
    pub fn center(self) -> MapPosition {
        let origin = self.origin();
        MapPosition::new(origin.x + GRASS_CELL_SIDE_LENGTH * 0.5, origin.y + GRASS_CELL_SIDE_LENGTH * 0.5)
    }

    /// How far the nearest place of the cell is from `position`; zero inside.
    pub fn distance_to(self, position: MapPosition) -> f32 {
        let origin = self.origin();
        let outside = |coordinate: f32, start: f32| (start - coordinate).max(coordinate - start - GRASS_CELL_SIDE_LENGTH).max(0.0);
        outside(position.x, origin.x).hypot(outside(position.y, origin.y))
    }
}

/// The cells of a map of `block_count` blocks that come within `distance` of `position`, nearest first.
pub fn cells_around(position: MapPosition, distance: f32, block_count: (u16, u16)) -> Vec<GrassCell> {
    let range = |coordinate: f32, blocks: u16| {
        let cell_at = |coordinate: f32| (coordinate / GRASS_CELL_SIDE_LENGTH).floor().max(0.0) as u16;
        cell_at(coordinate - distance)..cell_at(coordinate + distance).saturating_add(1).min(blocks * CELLS_PER_BLOCK_SIDE)
    };
    let mut cells: Vec<GrassCell> = range(position.y, block_count.1).flat_map(|y| range(position.x, block_count.0).map(move |x| GrassCell { x, y })).filter(|cell| cell.distance_to(position) <= distance).collect();
    cells.sort_by(|first, second| first.distance_to(position).total_cmp(&second.distance_to(position)));
    cells
}

/// The tufts of one cell.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct GrassCellField {
    /// World positions of the middle of the tufts' lower edges, those with the same picture next to each other.
    pub positions: Vec<Vec3>,
    /// Which of the positions each picture has.
    pub ranges: [Range<u32>; GRASS_PICTURE_COUNT],
}

impl GrassCellField {
    /// Grows the tufts of `cell`. `grass_height` tells the height of the ground at a map position, or `None` where no
    /// grass grows.
    pub fn grow(cell: GrassCell, mut grass_height: impl FnMut(MapPosition) -> Option<f32>) -> Self {
        let origin = cell.origin();
        let mut random = EffectRandom::new(u64::from(cell.x) << 16 | u64::from(cell.y));
        let place_count = (GRASS_CELL_SIDE_LENGTH * GRASS_CELL_SIDE_LENGTH * PLACES_PER_AREA).round() as usize;
        let mut positions_by_picture: [Vec<Vec3>; GRASS_PICTURE_COUNT] = Default::default();
        for _ in 0..place_count {
            let place = MapPosition::new(origin.x + random.fraction() * GRASS_CELL_SIDE_LENGTH, origin.y + random.fraction() * GRASS_CELL_SIDE_LENGTH);
            let depth = if random.index(DEEPER_TUFT_CHANCE) == 0 { TUFT_DEPTH * (1.0 + DEEPER_TUFT_SHARE * random.fraction()) } else { TUFT_DEPTH };
            if let Some(height) = grass_height(place) {
                let position = place.to_world(height - depth);
                positions_by_picture[picture_at(position)].push(position);
            }
        }
        let mut field = Self::default();
        for (range, positions) in field.ranges.iter_mut().zip(positions_by_picture) {
            let start = field.positions.len() as u32;
            field.positions.extend(positions);
            *range = start..field.positions.len() as u32;
        }
        field
    }
}

#[cfg(test)]
#[path = "../../../../tests/unit/client/app/grass_field.rs"]
mod tests;
