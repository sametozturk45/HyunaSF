//! Unit tests of `src/client/app/src/pack_location.rs`; compiled into that module as its `tests` child.

use super::*;

#[test]
fn the_pack_folder_is_found_from_a_nested_folder() {
    let root = std::env::temp_dir().join(format!("hyunasf-pack-location-{}", std::process::id()));
    let packs = root.join(REPOSITORY_PACK_DIRECTORY);
    let nested = root.join("src/client/app");
    std::fs::create_dir_all(&packs).unwrap();
    std::fs::create_dir_all(&nested).unwrap();
    assert_eq!(pack_directory_above(&nested), Some(packs));
    assert_eq!(pack_directory_above(Path::new("/")), None);
    std::fs::remove_dir_all(&root).unwrap();
}
