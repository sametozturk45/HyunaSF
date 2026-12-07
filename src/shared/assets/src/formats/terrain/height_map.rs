//! `height.raw`: the heights of one block. No header: 131 x 131 little endian `u16`, row by row
//! (`CTerrainImpl::LoadHeightMap`, `m_awRawHeightMap`).
//!
//! A block has 128 x 128 cells, so 129 x 129 corner heights; the file adds one more row / column on every side
//! (a copy of the neighbouring blocks' edge) so normals can be computed without touching the neighbours. Vertex
//! `(0, 0)` of the block is therefore at raw position `(1, 1)` (`CTerrainImpl::GetHeightMapValue`).
//! World height = raw value * `HeightScale` of the map's `setting.txt`. Like the client, only the first
//! 131 * 131 * 2 bytes are used; a longer file is accepted.

use super::{BLOCK_CELL_COUNT, CELL_SIZE, TerrainError, leading_bytes, little_endian_u16_values};

/// Values along one side of the file (`HEIGHTMAP_RAW_XSIZE`).
pub const RAW_SIDE: usize = BLOCK_CELL_COUNT + 3;
/// Corner heights along one side of a block (`HEIGHTMAP_XSIZE`).
pub const VERTEX_SIDE: usize = BLOCK_CELL_COUNT + 1;
const BORDER: i32 = 1;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HeightMap {
    /// `RAW_SIDE * RAW_SIDE` values, row by row, border included.
    raw_values: Vec<u16>,
}

impl HeightMap {
    pub fn parse(data: &[u8]) -> Result<Self, TerrainError> {
        let data = leading_bytes(data, RAW_SIDE * RAW_SIDE * 2, "height.raw")?;
        Ok(Self { raw_values: little_endian_u16_values(data) })
    }

    /// A map of one height everywhere.
    pub fn flat(raw_height: u16) -> Self {
        Self { raw_values: vec![raw_height; RAW_SIDE * RAW_SIDE] }
    }

    /// Every value of the file, row by row, border included ([`RAW_SIDE`] per row).
    pub fn raw_values(&self) -> &[u16] {
        &self.raw_values
    }

    /// The raw height of a vertex; `-1` and `129` reach the border copied from the neighbouring blocks. `None`
    /// outside `-1..=129`.
    pub fn raw_height(&self, vertex_x: i32, vertex_y: i32) -> Option<u16> {
        let in_range = |vertex: i32| (-BORDER..RAW_SIDE as i32 - BORDER).contains(&vertex);
        if !in_range(vertex_x) || !in_range(vertex_y) {
            return None;
        }
        Some(self.raw_values[(vertex_y + BORDER) as usize * RAW_SIDE + (vertex_x + BORDER) as usize])
    }

    /// The interpolated raw height at a position inside the block, in world units from the block's corner
    /// (`0.0..=25600.0` on both axes); multiply by the map's height scale for the world height. `None` outside.
    ///
    /// Same surface as `CTerrain::GetHeight`: each cell is two triangles split along the diagonal from its
    /// `(x, y)` corner to its `(x + 1, y + 1)` corner. (The client first rounds the position down to whole units;
    /// here the fraction is kept, which gives the same value at whole units.)
    pub fn sample_raw_height(&self, local_x: f32, local_y: f32) -> Option<f32> {
        let block_size = (BLOCK_CELL_COUNT as u32 * CELL_SIZE) as f32;
        if !(0.0..=block_size).contains(&local_x) || !(0.0..=block_size).contains(&local_y) {
            return None;
        }
        let cell_size = CELL_SIZE as f32;
        let (cell_x, cell_y) = ((local_x / cell_size) as i32, (local_y / cell_size) as i32);
        let (distance_x, distance_y) = (local_x / cell_size - cell_x as f32, local_y / cell_size - cell_y as f32);
        let height = |vertex_x: i32, vertex_y: i32| self.raw_height(vertex_x, vertex_y).map(f32::from);

        let near = height(cell_x, cell_y)?;
        let far = height(cell_x + 1, cell_y + 1)?;
        let (slope_x, slope_y) = if distance_x <= distance_y {
            let third = height(cell_x, cell_y + 1)?;
            (far - third, third - near)
        } else {
            let third = height(cell_x + 1, cell_y)?;
            (third - near, far - third)
        };
        Some(near + distance_x * slope_x + distance_y * slope_y)
    }

    /// The surface normal at a vertex of the block (`0..=128`), unit length, in game axes (Z up), for a map with
    /// the given height scale (`CTerrain::CalculateNormal`: central differences over the two neighbours).
    pub fn normal(&self, vertex_x: i32, vertex_y: i32, height_scale: f32) -> Option<[f32; 3]> {
        let vertex_range = 0..VERTEX_SIDE as i32;
        if !vertex_range.contains(&vertex_x) || !vertex_range.contains(&vertex_y) {
            return None;
        }
        let height = |x: i32, y: i32| self.raw_height(x, y).map(f32::from);
        let x = -height_scale * (height(vertex_x - 1, vertex_y)? - height(vertex_x + 1, vertex_y)?);
        let y = -height_scale * (height(vertex_x, vertex_y - 1)? - height(vertex_x, vertex_y + 1)?);
        let z = 2.0 * CELL_SIZE as f32;
        let length = (x * x + y * y + z * z).sqrt();
        // In the client's own storage X is negated again at draw time (`kNormal.x = -(*pchNormal++)`) together with
        // the Y flip of the positions; the vector returned here is the plain geometric normal: it leans downhill.
        Some([-x / length, -y / length, z / length])
    }
}

#[cfg(test)]
#[path = "../../../../../../tests/unit/shared/assets/formats/terrain/height_map.rs"]
mod tests;
