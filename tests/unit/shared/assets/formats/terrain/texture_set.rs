//! Unit tests of `src/shared/assets/src/formats/terrain/texture_set.rs`; compiled into that module as its `tests` child.

use super::*;

const SAMPLE: &[u8] = b"TextureSet\r\n\r\nTextureCount 3\r\n\r\nStart Texture001\r\n    \"d:\\ymir work\\terrainmaps\\field01.dds\"\r\n    5.000000\r\n    6.000000\r\n    0.250000\r\n    0.500000\r\n    1\r\n    10\r\n    20\r\nEnd Texture001\r\nStart Texture003\r\n    \"b.dds\" 1 1 0 0 0 0 0\r\nEnd Texture003\r\n";

#[test]
fn textures_fill_their_slots() {
    let set = TextureSet::parse(SAMPLE).unwrap();
    assert_eq!(set.texture_count(), 3);
    assert!(set.texture(0).is_none());
    let first = set.texture(1).unwrap();
    assert_eq!(first.file_name, "d:\\ymir work\\terrainmaps\\field01.dds");
    assert_eq!((first.u_scale, first.v_scale, first.u_offset, first.v_offset), (5.0, 6.0, 0.25, 0.5));
    assert!(first.splat);
    assert_eq!((first.begin_height, first.end_height), (10, 20));
    assert!(set.texture(2).is_none());
    assert_eq!(set.texture(3).unwrap().file_name, "b.dds");
    assert!(set.texture(4).is_none());
}

#[test]
fn texture_coordinates_follow_the_matrix() {
    let set = TextureSet::parse(SAMPLE).unwrap();
    // One patch (16 cells * 200 units) is one texture repeat before the texture's own scale.
    let (u, v) = set.texture(1).unwrap().texture_coordinates(3200.0, -3200.0);
    assert!((u - (5.0 + 0.25)).abs() < 1e-5);
    assert!((v - (6.0 - 0.5)).abs() < 1e-5);
}

#[test]
fn broken_sets_are_errors() {
    assert!(TextureSet::parse(b"TextureCount 1\n").is_err());
    assert!(TextureSet::parse(b"TextureSet\n").is_err());
    assert!(TextureSet::parse(b"TextureSet\nTextureCount 1\nStart Texture001\n\"a.dds\" 1 1\nEnd\n").is_err());
    assert!(TextureSet::parse(b"TextureSet\nTextureCount 300\n").is_err());
    assert!(TextureSet::parse(b"TextureSet\nTextureCount -1\n").is_err());
}
