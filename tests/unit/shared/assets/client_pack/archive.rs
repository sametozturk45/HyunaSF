//! Unit tests of `src/shared/assets/src/client_pack/archive.rs`; compiled into that module as its `tests` child.

use super::*;
use crate::formats::eter_pack_index::encode_pack_index;

fn plain_entry(filename: &str, content: &[u8], position: u64) -> PackEntry {
    PackEntry {
        id: 0,
        filename: filename.to_string(),
        filename_crc: crc32(filename.as_bytes()),
        stored_size: content.len() as u64,
        data_crc: crc32(content),
        data_position: position,
        storage_type: StorageType::Plain,
    }
}

#[test]
fn plain_pack_is_read_from_disk() {
    let directory = std::env::temp_dir().join(format!("hyunasf-pack-archive-test-{}", std::process::id()));
    std::fs::create_dir_all(&directory).unwrap();
    let entries = [plain_entry("a/first.txt", b"first", 0), plain_entry("a/second.txt", b"second", 5)];
    std::fs::write(directory.join("sample.nid"), encode_pack_index(&entries)).unwrap();
    std::fs::write(directory.join("sample.nidx"), b"firstsecond").unwrap();

    let archive = PackArchive::open(&directory, "sample").unwrap();
    assert_eq!(archive.entries().len(), 2);
    let entry = archive.find("A\\Second.TXT").unwrap();
    assert_eq!(archive.read(entry).unwrap(), b"second");
    assert!(archive.find("a/third.txt").is_none());
    std::fs::remove_dir_all(&directory).unwrap();
}

#[test]
fn checksum_mismatch_and_unreadable_types_are_errors() {
    let mut entry = plain_entry("a.txt", b"data", 0);
    entry.storage_type = StorageType::CompressedEncrypted;
    entry.data_crc ^= 1;
    assert!(decode_entry(&entry, b"data".to_vec()).unwrap_err().to_string().contains("sağlama"));
    entry.storage_type = StorageType::HybridCrypt;
    assert!(decode_entry(&entry, b"data".to_vec()).is_err());
}

#[test]
fn a_pack_whose_data_file_is_cut_into_parts_is_read() {
    let directory = std::env::temp_dir().join(format!("hyunasf-pack-archive-parts-test-{}", std::process::id()));
    std::fs::create_dir_all(&directory).unwrap();
    let entries = [plain_entry("a/first.txt", b"first", 0), plain_entry("a/second.txt", b"second", 5)];
    std::fs::write(directory.join("sample.nid"), encode_pack_index(&entries)).unwrap();
    // The border falls inside the second file.
    std::fs::write(directory.join("sample.nidx.part000"), b"firstsec").unwrap();
    std::fs::write(directory.join("sample.nidx.part001"), b"ond").unwrap();

    let archive = PackArchive::open(&directory, "sample").unwrap();
    assert_eq!(archive.data_size().unwrap(), 11);
    assert_eq!(archive.read(archive.find("a/first.txt").unwrap()).unwrap(), b"first");
    assert_eq!(archive.read(archive.find("a/second.txt").unwrap()).unwrap(), b"second");
    std::fs::remove_dir_all(&directory).unwrap();
}
