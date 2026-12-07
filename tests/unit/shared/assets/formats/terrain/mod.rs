//! Unit tests of `src/shared/assets/src/formats/terrain/mod.rs`; compiled into that module as its `tests` child.

use super::*;

#[test]
fn sizes_match_the_client() {
    assert_eq!(BLOCK_SIZE, 25_600);
    assert_eq!(ATTRIBUTE_CELL_SIZE, 100);
}

#[test]
fn block_folders_are_six_digits() {
    assert_eq!(block_directory_name(1, 4), "001004");
    assert_eq!(block_directory_name(0, 0), "000000");
    assert_eq!(block_directory_name(255, 255), "255255");
    assert_eq!(parse_block_directory_name("001004"), Some((1, 4)));
    assert_eq!(parse_block_directory_name("1004"), None);
    assert_eq!(parse_block_directory_name("00100a"), None);
}

#[test]
fn grid_headers_are_checked() {
    let header = |magic: u16, width: u16, height: u16| [magic.to_le_bytes(), width.to_le_bytes(), height.to_le_bytes()].concat();
    let mut data = header(7, 4, 4);
    data.push(9);
    assert_eq!(GridFileHeader::strip(&data, 7, 4, "test").unwrap(), [9]);
    assert!(GridFileHeader::strip(&data, 8, 4, "test").is_err());
    assert!(GridFileHeader::strip(&data, 7, 5, "test").is_err());
    assert!(GridFileHeader::strip(&data[..5], 7, 4, "test").is_err());
}
