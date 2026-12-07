//! Unit tests of `src/shared/assets/src/formats/terrain/water_map.rs`; compiled into that module as its `tests` child.

use super::*;

fn file(layer_count: u8, layers: &[u8], heights: &[u8]) -> Vec<u8> {
    let mut data = Vec::new();
    for field in [WATER_MAP_MAGIC, 128, 128] {
        data.extend_from_slice(&field.to_le_bytes());
    }
    data.push(layer_count);
    data.extend_from_slice(layers);
    data.extend_from_slice(heights);
    data
}

fn layers_with(cell: usize, layer: u8) -> Vec<u8> {
    let mut layers = vec![NO_WATER; WATER_SIDE * WATER_SIDE];
    layers[cell] = layer;
    layers
}

#[test]
fn heights_are_read_as_long() {
    let heights: Vec<u8> = [30_000_i32, -1].iter().flat_map(|height| height.to_le_bytes()).collect();
    let mut layers = layers_with(WATER_SIDE + 2, 0);
    layers[5] = 1;
    let map = WaterMap::parse(&file(2, &layers, &heights)).unwrap();
    assert_eq!(map.layer_heights, [30_000, -1]);
    assert_eq!(map.layer(2, 1), Some(0));
    assert_eq!(map.raw_height(2, 1), Some(30_000));
    assert_eq!(map.layer(5, 0), Some(1));
    assert_eq!(map.raw_height(5, 0), None, "a layer of height -1 has no surface");
    assert_eq!(map.layer(0, 0), None);
    assert_eq!(map.layer(128, 0), None);
    assert!(map.has_water());
    assert!(!WaterMap::empty().has_water());
}

#[test]
fn heights_are_read_as_word() {
    let map = WaterMap::parse(&file(1, &layers_with(0, 0), &12_345_u16.to_le_bytes())).unwrap();
    assert_eq!(map.raw_height(0, 0), Some(12_345));
}

#[test]
fn a_layer_past_the_heights_has_no_surface() {
    let map = WaterMap::parse(&file(0, &layers_with(0, 3), &[])).unwrap();
    assert_eq!(map.layer(0, 0), Some(3));
    assert_eq!(map.raw_height(0, 0), None);
}

#[test]
fn broken_files_are_errors() {
    let layers = vec![NO_WATER; WATER_SIDE * WATER_SIDE];
    assert!(WaterMap::parse(&file(1, &layers, &[0; 3])).is_err());
    assert!(WaterMap::parse(&file(0, &layers[1..], &[])).is_err());
    let mut header_only = file(0, &[], &[]);
    header_only.pop();
    assert!(WaterMap::parse(&header_only).is_err());
}
