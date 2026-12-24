//! Unit tests of `src/shared/assets/src/client_pack/collection.rs`; compiled into that module as its `tests` child.

use super::*;
use crate::formats::crc32::crc32;
use crate::formats::eter_pack_index::{StorageType, encode_pack_index};

#[test]
fn pack_list_is_pairs_after_the_mode_line() {
    assert_eq!(parse_pack_list("PACK\r\n*\r\npatch\r\n*\r\nroot\r\n*\r\npatch\r\n").unwrap(), ["patch", "root"]);
    assert!(parse_pack_list("*\npatch\n").is_err());
    assert_eq!(parse_pack_list("FILE\n").unwrap(), Vec::<String>::new());
}

fn write_pack(directory: &Path, name: &str, files: &[(&str, &[u8])]) {
    let mut data = Vec::new();
    let entries: Vec<PackEntry> = files
        .iter()
        .map(|(filename, content)| {
            let entry = PackEntry {
                id: 0,
                filename: filename.to_string(),
                filename_crc: crc32(filename.as_bytes()),
                stored_size: content.len() as u64,
                data_crc: crc32(content),
                data_position: data.len() as u64,
                storage_type: StorageType::Plain,
            };
            data.extend_from_slice(content);
            entry
        })
        .collect();
    std::fs::write(directory.join(format!("{name}.nid")), encode_pack_index(&entries)).unwrap();
    std::fs::write(directory.join(format!("{name}.nidx")), data).unwrap();
}

#[test]
fn earlier_packs_override_later_ones_and_missing_packs_are_skipped() {
    let directory = std::env::temp_dir().join(format!("hyunasf-pack-collection-test-{}", std::process::id()));
    std::fs::create_dir_all(&directory).unwrap();
    write_pack(&directory, "patch", &[("icon/a.tga", b"new")]);
    write_pack(&directory, "base", &[("icon/a.tga", b"old"), ("icon/b.tga", b"b")]);
    std::fs::write(directory.join(PACK_LIST_FILE_NAME), "PACK\n*\npatch\n*\nmissing\n*\nbase\n").unwrap();

    let collection = PackCollection::open(&directory).unwrap();
    assert_eq!(collection.pack_names(), ["patch", "base"]);
    assert_eq!(collection.read("ICON\\A.tga").unwrap(), b"new");
    assert_eq!(collection.read("icon/b.tga").unwrap(), b"b");
    assert_eq!(collection.find("icon/a.tga").unwrap().archive.name(), "patch");
    assert_eq!(collection.distinct_path_count(), 2);
    assert!(collection.read("icon/c.tga").is_err());
    assert!(collection.archive("nothing").is_err());
    assert_eq!(collection.archive("BASE").unwrap().entries().len(), 2);
    std::fs::remove_dir_all(&directory).unwrap();
}

/// The shipped packs, when they are there: the packs were read from the dictionary of the running original client.
#[test]
fn shipped_duplicates_come_from_the_pack_the_original_client_uses() {
    let directory = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../data/client/pack");
    let Ok(packs) = PackCollection::open(&directory) else { return };
    let pack_of = |path: &str| packs.find(path).map(|located| located.archive.name().to_string());
    // A later pack wins over an earlier one here ...
    assert_eq!(pack_of("d:/ymir work/environment/skybox/smhtower_l.dds").as_deref(), Some("yw_etc"));
    // ... and the pack at the top of the list there.
    assert_eq!(pack_of("d:/ymir work/zone/c/building/c1-031-tower.gr2").as_deref(), Some("patch_halloween_2025"));
}
