//! Unit tests of `src/shared/assets/src/formats/eter_pack_index.rs`; compiled into that module as its `tests` child.

use super::*;
use crate::formats::crc32::crc32;

fn entry(filename: &str, position: u64) -> PackEntry {
    PackEntry {
        id: 1,
        filename: filename.to_string(),
        filename_crc: crc32(filename.as_bytes()),
        stored_size: 10,
        data_crc: 7,
        data_position: position,
        storage_type: StorageType::CompressedEncrypted,
    }
}

#[test]
fn entries_round_trip_and_free_slots_are_skipped() {
    let mut free_slot = entry("deleted.txt", 512);
    free_slot.filename_crc = 0;
    let entries = vec![entry("icon/item/00010.tga", 0), free_slot, entry("d:/ymir work/item/weapon/sword.gr2", 256)];
    let parsed = parse_pack_index(&encode_pack_index(&entries)).unwrap();
    assert_eq!(parsed, [entries[0].clone(), entries[2].clone()]);
}

#[test]
fn malformed_indexes_are_errors() {
    assert_eq!(parse_pack_index(b"EPKD"), Err(PackIndexError::Truncated));
    assert_eq!(parse_pack_index(b"XXXX\x02\0\0\0\0\0\0\0"), Err(PackIndexError::WrongMagic));
    assert_eq!(parse_pack_index(b"EPKD\x03\0\0\0\0\0\0\0"), Err(PackIndexError::UnsupportedVersion(3)));
    assert_eq!(parse_pack_index(b"EPKD\x02\0\0\0\x05\0\0\0"), Err(PackIndexError::EntryCountMismatch { declared: 5, available: 0 }));
}

#[test]
fn paths_are_normalized_like_the_client() {
    assert_eq!(normalize_pack_path("D:\\Ymir Work\\Item\\A.GR2"), "d:/ymir work/item/a.gr2");
}

#[test]
fn storage_type_codes_round_trip() {
    for code in 0..8 {
        assert_eq!(StorageType::from_code(code).code(), code);
    }
    assert!(StorageType::CompressedEncrypted.has_checksum());
    assert!(!StorageType::Plain.has_checksum());
}
