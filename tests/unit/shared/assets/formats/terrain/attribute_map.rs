//! Unit tests of `src/shared/assets/src/formats/terrain/attribute_map.rs`; compiled into that module as its `tests` child.

use super::*;

fn file(values: &[u8]) -> Vec<u8> {
    let mut data = Vec::new();
    for field in [ATTRIBUTE_MAP_MAGIC, 256, 256] {
        data.extend_from_slice(&field.to_le_bytes());
    }
    data.extend_from_slice(values);
    data
}

#[test]
fn attributes_are_read_row_by_row() {
    let mut values = vec![0; ATTRIBUTE_SIDE * ATTRIBUTE_SIDE];
    values[3 * ATTRIBUTE_SIDE + 2] = AttributeFlags::BLOCK | AttributeFlags::GRASS;
    values[255] = AttributeFlags::WATER | 0x30;
    let map = AttributeMap::parse(&file(&values)).unwrap();
    let blocked = map.attribute(2, 3).unwrap();
    assert!(blocked.is_blocked() && blocked.is_grass() && !blocked.is_water() && !blocked.bans_player_killing());
    let water = map.attribute(255, 0).unwrap();
    assert!(water.is_water());
    assert!(water.is_on(0x30) && water.is_on(0x3F) && !water.is_on(0x20));
    assert_eq!(map.attribute(256, 0), None);
    assert_eq!(AttributeMap::empty().attribute(0, 0), Some(AttributeFlags(0)));
}

#[test]
fn broken_files_are_errors() {
    let values = vec![0; ATTRIBUTE_SIDE * ATTRIBUTE_SIDE];
    assert!(AttributeMap::parse(&file(&values[1..])).is_err());
    let mut wrong_magic = file(&values);
    wrong_magic[0] = 0;
    assert!(AttributeMap::parse(&wrong_magic).is_err());
    let mut wrong_size = file(&values);
    wrong_size[2] = 128;
    assert!(AttributeMap::parse(&wrong_size).is_err());
    assert!(AttributeMap::parse(&[0x4A, 0x0A]).is_err());
}
