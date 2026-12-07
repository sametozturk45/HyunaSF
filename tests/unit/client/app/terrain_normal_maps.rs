//! Unit tests of `src/client/app/src/terrain_normal_maps.rs`; compiled into that module as its `tests` child.

use super::*;

#[test]
fn the_first_matching_rule_names_the_normal_map() {
    assert_eq!(normal_map_path("D:\\Ymir Work\\TerrainMaps\\b\\Tile01.dds"), "d:/ymir work/terrainmaps/temp/normalmaps/tile_final_normal.dds");
    // "sand02" is tested before the general "sand".
    assert_ne!(normal_map_path("x/sand02.dds"), normal_map_path("x/sand_plain.dds"));
    assert_eq!(normal_map_path("x/unheard_of.dds"), format!("{NORMAL_MAP_DIRECTORY}{DEFAULT_NORMAL_MAP_FILE}"));
}

#[test]
fn rules_are_lower_case_like_the_names_they_are_tested_against() {
    assert!(NORMAL_MAP_RULES.iter().all(|(pattern, file)| *pattern == pattern.to_lowercase() && *file == file.to_lowercase()));
}
