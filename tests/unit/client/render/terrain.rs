//! Unit tests of `src/client/render/src/terrain.rs`; compiled into that module as its `tests` child.

use super::*;

#[test]
fn a_grid_cell_is_two_triangles_along_the_main_diagonal() {
    assert_eq!(grid_triangle_indices(2), [0, 2, 3, 0, 3, 1]);
    assert_eq!(grid_triangle_indices(3).len(), 4 * 6);
    assert_eq!(&grid_triangle_indices(3)[6..12], [1, 4, 5, 1, 5, 2]);
    assert!(grid_triangle_indices(1).is_empty() && grid_triangle_indices(0).is_empty());
}

#[test]
fn grid_triangles_face_up_when_rows_run_toward_negative_y() {
    // Vertex (column, row) at (column, -row, 0), as the map is drawn.
    let position = |index: u32| Vec3::new((index % 2) as f32, -((index / 2) as f32), 0.0);
    for triangle in grid_triangle_indices(2).chunks(3) {
        let normal = (position(triangle[1]) - position(triangle[0])).cross(position(triangle[2]) - position(triangle[0]));
        assert!(normal.z > 0.0, "{triangle:?}");
    }
}

#[test]
fn the_layer_uniform_matches_the_shader_layout() {
    assert_eq!(size_of::<TerrainLayerUniform>(), 3 * 16);
    assert_eq!(size_of::<TerrainVertex>(), 24);
}
