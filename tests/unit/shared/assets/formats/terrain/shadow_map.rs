//! Unit tests of `src/shared/assets/src/formats/terrain/shadow_map.rs`; compiled into that module as its `tests` child.

use super::*;

#[test]
fn colours_unpack_five_bit_channels() {
    assert_eq!(ShadowMap::colour_of(0x7FFF), [248, 248, 248]);
    assert_eq!(ShadowMap::colour_of(0b11111_00000_00001), [248, 0, 8]);
    assert_eq!(ShadowMap::colour_of(0), [0, 0, 0]);
}

#[test]
fn values_are_sampled_by_position() {
    let mut data = vec![0xFF; SHADOW_SIDE * SHADOW_SIDE * 2];
    // Value (1, 0) is black.
    data[2] = 0;
    data[3] = 0;
    let map = ShadowMap::parse(&data).unwrap();
    assert_eq!(map.colour_at(0.0, 0.0), [248, 248, 248]);
    assert_eq!(map.colour_at(100.0, 0.0), [0, 0, 0]);
    assert_eq!(map.colour_at(-1.0, 0.0), [255, 255, 255]);
    assert_eq!(map.colour_at(25_600.0, 0.0), [255, 255, 255]);
    assert_eq!(ShadowMap::unshadowed().colour_at(10.0, 10.0), [248, 248, 248]);
    assert!(ShadowMap::parse(&data[1..]).is_err());
}
