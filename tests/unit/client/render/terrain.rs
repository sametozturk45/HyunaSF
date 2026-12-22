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

/// The indices of the grid's cells (column, row), in the order given.
fn cells(vertices_per_side: u32, cells: &[(u32, u32)]) -> Vec<u32> {
    cells.iter().flat_map(|(column, row)| cell_triangle_indices(vertices_per_side, *column, *row)).collect()
}

#[test]
fn a_full_mask_covers_the_whole_grid_and_an_empty_one_nothing() {
    assert_eq!(covered_triangle_indices(5, 16, &[255; 16 * 16]), grid_triangle_indices(5));
    assert!(covered_triangle_indices(5, 16, &[0; 16 * 16]).is_empty());
}

#[test]
fn a_layer_is_drawn_only_on_the_cells_its_mask_reaches() {
    // Four cells a side, four texels each. The faintest texel counts.
    let mut mask = [0; 16 * 16];
    mask[6 * 16 + 10] = 1;
    assert_eq!(covered_triangle_indices(5, 16, &mask), cells(5, &[(2, 1)]));
}

#[test]
fn a_texel_on_the_edge_of_a_cell_also_covers_the_neighbor_it_blends_into() {
    let mut mask = [0; 16 * 16];
    mask[6 * 16 + 8] = 255;
    assert_eq!(covered_triangle_indices(5, 16, &mask), cells(5, &[(1, 1), (2, 1)]));
    let mut mask_before_the_edge = [0; 16 * 16];
    mask_before_the_edge[6 * 16 + 7] = 255;
    assert_eq!(covered_triangle_indices(5, 16, &mask_before_the_edge), cells(5, &[(1, 1), (2, 1)]));
    let mut corner_mask = [0; 16 * 16];
    corner_mask[16 * 16 - 1] = 255;
    assert_eq!(covered_triangle_indices(5, 16, &corner_mask), cells(5, &[(3, 3)]));
}
