//! From a block's map files to the arrays the renderer draws: the height grid, the water surface
//! and the texture layers. Pure: no GPU, no packs.

use hyunasf_assets::formats::terrain::CELL_SIZE;
use hyunasf_assets::formats::terrain::height_map::{HeightMap, VERTEX_SIDE};
use hyunasf_assets::formats::terrain::texture_set::{TERRAIN_TEXTURE_COORDINATE_BASE, TerrainTexture};
use hyunasf_assets::formats::terrain::tile_map::TileMap;
use hyunasf_assets::formats::terrain::water_map::{WATER_SIDE, WATER_TEXTURE_COORDINATE_BASE, WaterMap};
use hyunasf_render::{TerrainVertex, WaterVertex};

use crate::map_coordinates::{MapPosition, world_direction_from_map};

/// Vertices along one side of a block's height grid.
pub const BLOCK_VERTICES_PER_SIDE: u32 = VERTEX_SIDE as u32;

/// Depth (in raw height units) at which water hides the ground completely (`CMapOutdoor::m_fOpaqueWaterDepth`).
pub const OPAQUE_WATER_DEPTH: f32 = 400.0;
/// The client never lets water get more opaque than this share (`fTransparentWaterDepth = 0.8 * opaque depth`).
pub const MAXIMUM_WATER_OPACITY: f32 = 0.8;
/// Water texture coordinates per world unit (`CMapOutdoor::RenderWater`: `m_fWaterTexCoordBase * 2`, V negated).
pub const WATER_TEXTURE_SCALE: [f32; 2] = [WATER_TEXTURE_COORDINATE_BASE * 2.0, -WATER_TEXTURE_COORDINATE_BASE * 2.0];

/// The block's height grid as vertices relative to the block's world origin: 129 x 129, row by row, rows running
/// along map y (so toward world -Y). Heights and normals as the client computes them (`CTerrain::CalculateNormal`).
pub fn terrain_vertices(height_map: &HeightMap, height_scale: f32) -> Vec<TerrainVertex> {
    let side = VERTEX_SIDE as i32;
    let mut vertices = Vec::with_capacity(VERTEX_SIDE * VERTEX_SIDE);
    for vertex_y in 0..side {
        for vertex_x in 0..side {
            let raw_height = height_map.raw_height(vertex_x, vertex_y).unwrap_or(0);
            let local = MapPosition::new((vertex_x as u32 * CELL_SIZE) as f32, (vertex_y as u32 * CELL_SIZE) as f32);
            let normal = height_map.normal(vertex_x, vertex_y, height_scale).unwrap_or([0.0, 0.0, 1.0]);
            vertices.push(TerrainVertex { position: local.to_world(f32::from(raw_height) * height_scale).to_array(), normal: world_direction_from_map(normal) });
        }
    }
    vertices
}

/// How opaque the water is over ground `depth` raw units below its surface, quantized to 255 steps like the client's
/// vertex color.
fn water_opacity(depth: f32) -> f32 {
    let visible_depth = depth.clamp(0.0, MAXIMUM_WATER_OPACITY * OPAQUE_WATER_DEPTH);
    (visible_depth / OPAQUE_WATER_DEPTH * 255.0).round() / 255.0
}

/// The block's water surface: one quad per water cell (two triangles), flat at the cell's water height, each corner
/// as opaque as the water is deep there (`CTerrain::_CalculateTerrainPatch`). Cells whose four corners are all dry
/// are left out. Returns vertices relative to the block's world origin and triangle indices.
pub fn water_surface(water_map: &WaterMap, height_map: &HeightMap, height_scale: f32) -> (Vec<WaterVertex>, Vec<u32>) {
    let (mut vertices, mut indices) = (Vec::new(), Vec::new());
    for cell_y in 0..WATER_SIDE {
        for cell_x in 0..WATER_SIDE {
            let Some(water_height) = water_map.raw_height(cell_x, cell_y) else {
                continue;
            };
            let corners = [(cell_x, cell_y), (cell_x, cell_y + 1), (cell_x + 1, cell_y), (cell_x + 1, cell_y + 1)];
            let opacities = corners.map(|(vertex_x, vertex_y)| {
                let ground_height = height_map.raw_height(vertex_x as i32, vertex_y as i32).unwrap_or(0);
                water_opacity(water_height as f32 - f32::from(ground_height))
            });
            if opacities.iter().all(|opacity| *opacity == 0.0) {
                continue;
            }
            let first_vertex = vertices.len() as u32;
            for ((vertex_x, vertex_y), opacity) in corners.into_iter().zip(opacities) {
                let local = MapPosition::new((vertex_x as u32 * CELL_SIZE) as f32, (vertex_y as u32 * CELL_SIZE) as f32);
                vertices.push(WaterVertex { position: local.to_world(water_height as f32 * height_scale).to_array(), opacity });
            }
            indices.extend_from_slice(&[first_vertex, first_vertex + 1, first_vertex + 2, first_vertex + 2, first_vertex + 1, first_vertex + 3]);
        }
    }
    (vertices, indices)
}

/// How many times the terrain shader repeats a ground texture over the length the texture set's base scale covers
/// once (`uv = UScale / 4` in `__HardwareTransformPatch_RenderPatchSplat`).
const SHADER_TEXTURE_REPEAT: f32 = 4.0;

/// A terrain texture's coordinate transform for the renderer: `(u, v) = (world x * [0] + [2], world y * [1] + [3])`.
/// The old client's terrain shader divides the texture set's coordinates (`TerrainTexture::texture_coordinates`,
/// which takes the same drawn x and y) by a quarter of the texture's u scale, so every texture whose two scales are
/// equal repeats four times per base length whatever its scale says. A texture without a u scale is laid out by the
/// texture set's own numbers.
pub fn texture_transform(texture: &TerrainTexture) -> [f32; 4] {
    let set_transform = [TERRAIN_TEXTURE_COORDINATE_BASE * texture.u_scale, -TERRAIN_TEXTURE_COORDINATE_BASE * texture.v_scale, texture.u_offset, -texture.v_offset];
    if texture.u_scale == 0.0 {
        return set_transform;
    }
    set_transform.map(|value| value * SHADER_TEXTURE_REPEAT / texture.u_scale)
}

/// The texture numbers a block paints with, in drawing order (rising). Number 0 is the editor's eraser and paints
/// nothing.
pub fn used_texture_numbers(tile_map: &TileMap) -> Vec<u8> {
    let usage = tile_map.texture_usage();
    (1..=u8::MAX).filter(|number| usage[usize::from(*number)] > 0).collect()
}

#[cfg(test)]
#[path = "../../../../tests/unit/client/app/terrain_geometry.rs"]
mod tests;
