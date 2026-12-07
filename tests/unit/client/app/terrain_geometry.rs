//! Unit tests of `src/client/app/src/terrain_geometry.rs`; compiled into that module as its `tests` child.

use hyunasf_assets::formats::terrain::height_map::RAW_SIDE;
use hyunasf_assets::formats::terrain::tile_map::RAW_SIDE as TILE_RAW_SIDE;

use super::*;

/// A height map whose raw value at file position (column, row) is given by `height`.
fn height_map(height: impl Fn(usize, usize) -> u16) -> HeightMap {
    let bytes: Vec<u8> = (0..RAW_SIDE * RAW_SIDE).flat_map(|index| height(index % RAW_SIDE, index / RAW_SIDE).to_le_bytes()).collect();
    HeightMap::parse(&bytes).unwrap()
}

/// A water file with one layer of the given raw height covering the cells `covered` says.
fn water_map(layer_height: i32, covered: impl Fn(usize, usize) -> bool) -> WaterMap {
    let mut bytes = Vec::new();
    for field in [5426u16, 128, 128] {
        bytes.extend_from_slice(&field.to_le_bytes());
    }
    bytes.push(1);
    bytes.extend((0..WATER_SIDE * WATER_SIDE).map(|index| if covered(index % WATER_SIDE, index / WATER_SIDE) { 0 } else { 0xFF }));
    bytes.extend_from_slice(&layer_height.to_le_bytes());
    WaterMap::parse(&bytes).unwrap()
}

#[test]
fn the_grid_runs_east_and_south_with_scaled_heights() {
    // Height rises to the east: raw 10 per column (file column = vertex column + 1).
    let vertices = terrain_vertices(&height_map(|column, _| column as u16 * 10), 0.5);
    assert_eq!(vertices.len(), 129 * 129);
    assert_eq!(vertices[0].position, [0.0, 0.0, 5.0]);
    assert_eq!(vertices[1].position, [200.0, 0.0, 10.0]);
    assert_eq!(vertices[129].position, [0.0, -200.0, 5.0]);
    assert_eq!(vertices[129 * 129 - 1].position, [25_600.0, -25_600.0, 645.0]);
    // The slope faces west (downhill), and is not tilted north or south.
    let normal = vertices[130].normal;
    assert!(normal[0] < 0.0 && normal[1] == 0.0 && normal[2] > 0.9, "{normal:?}");
}

#[test]
fn slopes_along_map_y_lean_toward_positive_world_y() {
    // Height rises with the row (to the south on the map, toward -Y in the world): downhill is world +Y.
    let vertices = terrain_vertices(&height_map(|_, row| row as u16 * 10), 1.0);
    let normal = vertices[130].normal;
    assert!(normal[1] > 0.0 && normal[0] == 0.0, "{normal:?}");
}

#[test]
fn flat_ground_points_straight_up() {
    assert!(terrain_vertices(&HeightMap::flat(100), 0.5).iter().all(|vertex| vertex.normal == [0.0, 0.0, 1.0] && vertex.position[2] == 50.0));
}

#[test]
fn water_covers_its_cells_and_fades_with_depth() {
    // Ground at raw 100; water at raw 300 over the single cell (2, 1).
    let (vertices, indices) = water_surface(&water_map(300, |x, y| (x, y) == (2, 1)), &HeightMap::flat(100), 0.5);
    assert_eq!((vertices.len(), indices), (4, vec![0, 1, 2, 2, 1, 3]));
    assert_eq!(vertices[0].position, [400.0, -200.0, 150.0]);
    assert_eq!(vertices[3].position, [600.0, -400.0, 150.0]);
    // 200 deep of 400: about half opaque.
    assert!((vertices[0].opacity - 0.5).abs() < 0.01);
}

#[test]
fn deep_water_is_capped_and_dry_cells_are_left_out() {
    let deep = water_surface(&water_map(10_000, |x, y| x < 2 && y == 0), &HeightMap::flat(0), 1.0).0;
    assert_eq!(deep.len(), 8);
    assert!(deep.iter().all(|vertex| (vertex.opacity - MAXIMUM_WATER_OPACITY).abs() < 0.01));
    // Water below the ground everywhere: nothing to draw.
    assert!(water_surface(&water_map(50, |_, _| true), &HeightMap::flat(100), 1.0).0.is_empty());
    assert!(water_surface(&WaterMap::empty(), &HeightMap::flat(0), 1.0).1.is_empty());
}

#[test]
fn the_texture_transform_is_the_asset_readers_divided_by_a_quarter_of_the_u_scale() {
    let mut texture = TerrainTexture { file_name: String::new(), u_scale: 5.0, v_scale: 3.0, u_offset: 0.25, v_offset: 0.5, splat: false, begin_height: 0, end_height: 0 };
    let transform = texture_transform(&texture);
    let (world_x, world_y) = (12_345.0, -6_789.0);
    let (u, v) = texture.texture_coordinates(world_x, world_y);
    let shader_divisor = texture.u_scale / 4.0;
    assert!((world_x * transform[0] + transform[2] - u / shader_divisor).abs() < 1e-3);
    assert!((world_y * transform[1] + transform[3] - v / shader_divisor).abs() < 1e-3);
    // Equal scales: four repeats per base length, whatever the scale.
    texture.v_scale = 5.0;
    assert!((texture_transform(&texture)[0] - 4.0 * TERRAIN_TEXTURE_COORDINATE_BASE).abs() < 1e-9);
    texture.u_scale = 0.0;
    assert_eq!(texture_transform(&texture)[0], 0.0);
}

#[test]
fn textures_are_listed_in_order() {
    let mut tiles = vec![3u8; TILE_RAW_SIDE * TILE_RAW_SIDE];
    tiles[0] = 0;
    tiles[1] = 7;
    tiles[2] = 1;
    assert_eq!(used_texture_numbers(&TileMap::parse(&tiles).unwrap()), [1, 3, 7]);
}
