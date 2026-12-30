//! Unit tests of `src/game/src/map_regions.rs`; compiled into that module as its `tests` child.

use super::*;

const SETTING: &str = "ScriptType\tMapSetting\n\nCellScale\t200\nHeightScale\t0.5\n\nMapSize\t4\t5\nBasePosition\t409600\t896000\nTextureSet\tx.txt\n";

#[test]
fn a_map_covers_its_base_position_plus_size_times_cells() {
    let region = region_from_files(1, "metin2_map_a1", SETTING, "597 682\n597 682\n80 601\n80 601\n").unwrap();
    assert_eq!((region.start_x, region.start_y, region.end_x, region.end_y), (409_600, 896_000, 409_600 + 200 * 128 * 4, 896_000 + 200 * 128 * 5));
    assert_eq!(region.spawn, (409_600 + 59_700, 896_000 + 68_200));
}

#[test]
fn settings_without_size_or_cell_scale_are_invalid() {
    assert!(region_from_files(1, "x", "CellScale 200\n", "0 0").is_none());
    assert!(region_from_files(1, "x", "MapSize 1 1\n", "0 0").is_none());
}

#[test]
fn positions_belong_to_the_first_map_that_contains_them() {
    let first = region_from_files(1, "a", SETTING, "0 0").unwrap();
    let regions = MapRegions::new(vec![first.clone()]);
    assert_eq!(regions.map_index_at(first.start_x, first.start_y), 1);
    assert_eq!(regions.map_index_at(first.end_x - 1, first.end_y - 1), 1);
    assert_eq!(regions.map_index_at(first.end_x, first.start_y), 0, "the end is exclusive");
    assert_eq!(regions.map_index_at(0, 0), 0, "no map there");
}

#[test]
fn the_shipped_maps_load() {
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../data/server/locale/map");
    let regions = MapRegions::load(&dir).expect("map index readable");
    assert!(regions.len() > 20, "{} maps", regions.len());
    let a1 = regions.region(1).expect("map 1 (metin2_map_a1)");
    assert_eq!(regions.map_index_at(a1.start_x + 100, a1.start_y + 100), 1);
}

/// The map 351 at the corner of the world, with a neighbour.
fn two_maps() -> MapRegions {
    let map = |index, start_x| MapRegion { index, name: "x".into(), start_x, start_y: 0, end_x: start_x + 1_000, end_y: 1_000, spawn: (start_x, 0) };
    MapRegions::new(vec![map(351, 0), map(1, 1_000)])
}

#[test]
fn a_private_map_is_known_by_its_number_and_covers_the_area_of_its_map() {
    assert_eq!((is_instance(9_999), is_instance(10_000)), (false, true));
    assert_eq!((base_map(351), base_map(3_519_999), base_map(10_000)), (351, 351, 1));
    assert_eq!(two_maps().region(3_510_007).map(|region| region.index), Some(351));
    assert_eq!((empire_of_map(10_004), empire_of_map(410_000), empire_of_map(3_510_000)), (1, 3, 0));
}

#[test]
fn nobody_walks_out_of_a_private_map() {
    let regions = two_maps();
    assert_eq!((regions.map_after_step(351, 1_500, 0), regions.map_after_step(1, 9_000, 0)), (1, 0), "shared maps follow the place");
    assert_eq!((regions.map_after_step(3_510_000, 1_500, 0), regions.map_after_step(3_510_000, 9_000, 0)), (3_510_000, 3_510_000));
}

#[test]
fn a_stored_place_is_in_the_private_map_only_when_it_lies_on_that_map() {
    let regions = two_maps();
    assert_eq!(regions.map_of_stored_place(3_510_002, 500, 500), 3_510_002);
    assert_eq!(regions.map_of_stored_place(3_510_002, 1_500, 500), 1, "the place is on another map");
    assert_eq!(regions.map_of_stored_place(41, 500, 500), 351, "for shared maps the place decides");
}
