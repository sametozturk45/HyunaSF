//! The grass around the played character on the GPU: cells of the map's field ([`crate::grass_field`]) are grown as the
//! character comes near and forgotten behind it.

use std::collections::HashMap;
use std::ops::Range;

use hyunasf_render::{AlphaMode, DrawList, GRASS_SIGHT_DISTANCE, GpuContext, GpuGrassInstances, GrassDraw, MeshMaterial, Renderer};

use crate::grass_field::{GRASS_CELL_SIDE_LENGTH, GRASS_PICTURE_COUNT, GRASS_PICTURE_PATHS, GrassCell, GrassCellField, cells_around, has_grass};
use crate::map_coordinates::MapPosition;
use crate::resource_manager::ResourceManager;

/// Cells are grown this much before they come into sight ...
const GROWING_DISTANCE: f32 = GRASS_SIGHT_DISTANCE + GRASS_CELL_SIDE_LENGTH;
/// ... and kept a little longer, so that walking to and fro grows nothing anew.
const KEEPING_DISTANCE: f32 = GROWING_DISTANCE + GRASS_CELL_SIDE_LENGTH;
/// Cells grown in one frame while walking. The grass in sight is there already then.
const CELLS_GROWN_PER_FRAME: usize = 1;

/// A cell with at least one tuft.
struct GrownCell {
    instances: GpuGrassInstances,
    /// Which of the instances each picture has.
    ranges: [Range<u32>; GRASS_PICTURE_COUNT],
}

/// The pictures of the tufts; `None` for one that could not be read (its tufts are not drawn).
type GrassMaterials = [Option<MeshMaterial>; GRASS_PICTURE_COUNT];

pub struct MapGrass {
    /// `None` on a map without grass.
    materials: Option<GrassMaterials>,
    /// The grown cells near the character; `None` for one where nothing grows.
    cells: HashMap<GrassCell, Option<GrownCell>>,
    /// The cells in sight, nearest first.
    seen_cells: Vec<GrassCell>,
    /// What could not be read, one sentence each.
    pub problems: Vec<String>,
}

impl MapGrass {
    /// The grass of the map called `map_name`; nothing grows before [`Self::follow`].
    pub fn of_map(context: &GpuContext, renderer: &Renderer, resources: &ResourceManager, map_name: &str) -> Self {
        let mut problems = Vec::new();
        let materials = has_grass(map_name).then(|| GRASS_PICTURE_PATHS.map(|path| resources.texture(context, path).map_err(|error| problems.push(format!("{error:#}"))).ok().map(|texture| renderer.create_material(context, &texture, AlphaMode::Opaque))));
        Self { materials, cells: HashMap::new(), seen_cells: Vec::new(), problems }
    }

    /// Keeps the grass around `position` on a map of `block_count` blocks. `is_loaded` tells whether the ground at a
    /// place is known yet, `grass_height` how high it is where grass grows. All the cells in sight are grown at once
    /// when none of them is there (entering the map, a jump); while walking one after the other.
    pub fn follow(&mut self, context: &GpuContext, position: MapPosition, block_count: (u16, u16), is_loaded: impl Fn(MapPosition) -> bool, grass_height: impl Fn(MapPosition) -> Option<f32>) {
        if self.materials.is_none() {
            return;
        }
        self.cells.retain(|cell, _| cell.distance_to(position) <= KEEPING_DISTANCE);
        let near_cells = cells_around(position, GROWING_DISTANCE, block_count);
        let grown_at_once = if self.cells.is_empty() { near_cells.len() } else { CELLS_GROWN_PER_FRAME };
        let missing: Vec<GrassCell> = near_cells.iter().copied().filter(|cell| !self.cells.contains_key(cell) && is_loaded(cell.center())).take(grown_at_once).collect();
        for cell in missing {
            let field = GrassCellField::grow(cell, &grass_height);
            let grown = (!field.positions.is_empty()).then(|| GrownCell { instances: GpuGrassInstances::new(&context.device, "grass cell", &field.positions), ranges: field.ranges.clone() });
            self.cells.insert(cell, grown);
        }
        self.seen_cells = near_cells;
        self.seen_cells.retain(|cell| cell.distance_to(position) <= GRASS_SIGHT_DISTANCE);
    }

    /// Tufts in the cells in sight.
    pub fn tuft_count(&self) -> usize {
        self.seen_cells.iter().filter_map(|cell| self.cells.get(cell)?.as_ref()).map(|grown| grown.instances.count() as usize).sum()
    }

    /// Adds the grass in sight to `draw_list`, one picture after the other, the nearest cells of each first.
    pub fn draw<'grass>(&'grass self, draw_list: &mut DrawList<'grass>) {
        for (picture, material) in self.materials.iter().flatten().enumerate() {
            let Some(material) = material else { continue };
            for grown in self.seen_cells.iter().filter_map(|cell| self.cells.get(cell)?.as_ref()) {
                draw_list.draw_grass(GrassDraw { instances: &grown.instances, instance_range: grown.ranges[picture].clone(), material });
            }
        }
    }
}
