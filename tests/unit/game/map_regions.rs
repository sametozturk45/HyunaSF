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
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../extern/legacy/server/main/srv1/share/locale/english/map");
    let regions = MapRegions::load(&dir).expect("map index readable");
    assert!(regions.len() > 20, "{} maps", regions.len());
    let a1 = regions.region(1).expect("map 1 (metin2_map_a1)");
    assert_eq!(regions.map_index_at(a1.start_x + 100, a1.start_y + 100), 1);
}
