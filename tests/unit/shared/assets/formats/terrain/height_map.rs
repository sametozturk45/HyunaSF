//! Unit tests of `src/shared/assets/src/formats/terrain/height_map.rs`; compiled into that module as its `tests` child.

use super::*;

/// A file whose raw value at raw position (x, y) is `value(x, y)`.
fn file_with(value: impl Fn(usize, usize) -> u16) -> Vec<u8> {
    (0..RAW_SIDE * RAW_SIDE).flat_map(|index| value(index % RAW_SIDE, index / RAW_SIDE).to_le_bytes()).collect()
}

#[test]
fn rejects_a_short_file_and_ignores_extra_bytes() {
    assert!(HeightMap::parse(&[0; 100]).is_err());
    assert!(HeightMap::parse(&vec![0; RAW_SIDE * RAW_SIDE * 2 - 1]).is_err());
    assert_eq!(HeightMap::parse(&vec![0; RAW_SIDE * RAW_SIDE * 2 + 3]).unwrap().raw_values().len(), RAW_SIDE * RAW_SIDE);
    assert!(HeightMap::parse(&vec![0; RAW_SIDE * RAW_SIDE * 2]).is_ok());
}

#[test]
fn vertex_zero_is_one_value_in_from_the_border() {
    let map = HeightMap::parse(&file_with(|x, y| (y * 1000 + x) as u16)).unwrap();
    assert_eq!(map.raw_height(0, 0), Some(1001));
    assert_eq!(map.raw_height(-1, -1), Some(0));
    assert_eq!(map.raw_height(129, 0), Some(1130));
    assert_eq!(map.raw_height(130, 0), None);
    assert_eq!(map.raw_height(0, -2), None);
}

#[test]
fn sampling_follows_the_two_triangles_of_a_cell() {
    // Only vertex (1, 0) is raised: it belongs to the "right" triangle of cell (0, 0) alone.
    let map = HeightMap::parse(&file_with(|x, y| if (x, y) == (2, 1) { 100 } else { 0 })).unwrap();
    assert_eq!(map.sample_raw_height(200.0, 0.0), Some(100.0));
    assert_eq!(map.sample_raw_height(100.0, 0.0), Some(50.0));
    assert_eq!(map.sample_raw_height(150.0, 50.0), Some(50.0), "right triangle: falls towards the diagonal");
    assert_eq!(map.sample_raw_height(50.0, 150.0), Some(0.0), "left triangle is flat");
    assert_eq!(map.sample_raw_height(100.0, 100.0), Some(0.0), "the diagonal joins two zero corners");
    assert_eq!(map.sample_raw_height(25600.0, 25600.0), Some(0.0), "the far edge is inside");
    assert_eq!(map.sample_raw_height(-0.5, 0.0), None);
    assert_eq!(map.sample_raw_height(0.0, 25600.5), None);
}

#[test]
fn normals_point_up_on_flat_ground_and_lean_downhill() {
    let flat = HeightMap::flat(500);
    assert_eq!(flat.normal(5, 5, 0.5), Some([0.0, 0.0, 1.0]));
    assert_eq!(flat.normal(129, 0, 0.5), None);

    // Height grows with x: 400 raw per vertex * 0.5 = 200 units per 200 unit cell, a 45 degree slope.
    let slope = HeightMap::parse(&file_with(|x, _| (x * 400) as u16)).unwrap();
    let normal = slope.normal(10, 10, 0.5).unwrap();
    assert!((normal[0] + std::f32::consts::FRAC_1_SQRT_2).abs() < 1e-6 && normal[1] == 0.0 && (normal[2] - std::f32::consts::FRAC_1_SQRT_2).abs() < 1e-6, "{normal:?}");
}
