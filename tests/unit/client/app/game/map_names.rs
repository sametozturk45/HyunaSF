//! Unit tests of `src/client/app/src/game/map_names.rs`; compiled into that module as its `tests` child.

use super::*;

#[test]
fn a_map_is_found_by_its_folder_however_that_is_written() {
    assert_eq!(map_name_key("metin2_map_a1"), Some("MAP_A1"));
    assert_eq!(map_name_key("Metin2_map_CapeDragonHead"), Some("MAP_CAPE"));
    assert_eq!(map_name_key("season1/metin2_map_WL_01"), Some("MAP_WL"));
    assert_eq!(map_name_key("metin2_map_a"), None);
}
