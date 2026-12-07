//! Unit tests of `src/shared/assets/src/formats/object/speed_tree.rs`; compiled into that module as its `tests` child.

use super::*;

fn token(id: u32, payload: &[u8]) -> Vec<u8> {
    [id.to_le_bytes().as_slice(), payload].concat()
}

fn text(id: u32, value: &str) -> Vec<u8> {
    [id.to_le_bytes().as_slice(), &(value.len() as u32).to_le_bytes(), value.as_bytes()].concat()
}

fn sample() -> Vec<u8> {
    let corners: Vec<u8> = [1u32.to_le_bytes().to_vec(), [0.0f32, 0.0, 0.5, 0.0, 0.5, 0.5, 0.0, 0.5].iter().flat_map(|value| value.to_le_bytes()).collect()].concat();
    [text(1000, HEADER_TEXT), token(1002, &[]), text(2000, "bark.tga"), token(2001, &1100.0f32.to_le_bytes()), token(2002, &[0]), token(2003, &100.0f32.to_le_bytes()), token(2006, &2000.0f32.to_le_bytes()), token(2007, &10.0f32.to_le_bytes()), token(2005, &253_674u32.to_le_bytes()), token(1007, &[]), text(4003, "leaves01.tga"), token(1008, &[]), token(10002, &corners), text(18005, ""), text(20002, "composite.dds")].concat()
}

#[test]
fn a_tree_is_read() {
    let tree = SpeedTree::parse(&sample()).unwrap();
    assert_eq!(tree.branch_texture.as_deref(), Some("bark.tga"));
    assert_eq!(tree.leaf_textures, ["leaves01.tga"]);
    assert_eq!((tree.size, tree.size_variance), (Some(2000.0), Some(10.0)));
    assert_eq!((tree.near_level_of_detail_distance, tree.far_level_of_detail_distance), (Some(100.0), Some(1100.0)));
    assert_eq!(tree.seed, Some(253_674));
    assert_eq!(tree.self_shadow_texture, None, "an empty text means none");
    assert_eq!(tree.composite_texture.as_deref(), Some("composite.dds"));
    assert_eq!(tree.leaf_atlas_corners, [[[0.0, 0.0], [0.5, 0.0], [0.5, 0.5], [0.0, 0.5]]]);
    assert_eq!(tree.extension_offset, None);
    assert_eq!(SpeedTree::texture_path("d:/ymir work/tree/a/oak.spt", "bark.tga"), "d:/ymir work/tree/a/bark.dds");
    assert_eq!(SpeedTree::texture_path("d:/ymir work/tree/a/oak.spt", "C:\\Documents\\x\\Bark.TGA"), "d:/ymir work/tree/a/bark.dds");
}

#[test]
fn the_branch_material_is_the_first_two_colors_of_its_token() {
    assert_eq!(SpeedTree::parse(&sample()).unwrap().branch_material(), None);
    let material: Vec<u8> = [1.0f32, 0.9, 0.8, 0.5, 0.4, 0.3, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 12.0].iter().flat_map(|value| value.to_le_bytes()).collect();
    let tree = SpeedTree::parse(&[sample(), token(8003, &material)].concat()).unwrap();
    assert_eq!(tree.branch_material(), Some(TreeMaterial { diffuse: [1.0, 0.9, 0.8], ambient: [0.5, 0.4, 0.3] }));
}

#[test]
fn the_extension_block_ends_reading() {
    let mut data = sample();
    let extension_at = data.len();
    data.extend(token(40_000, &[]));
    data.extend([1, 2, 3]);
    assert_eq!(SpeedTree::parse(&data).unwrap().extension_offset, Some(extension_at));
}

#[test]
fn broken_streams_are_errors() {
    assert!(SpeedTree::parse(&text(1000, "other")).is_err());
    let mut unknown = sample();
    unknown.extend(token(1013, &[]));
    assert!(SpeedTree::parse(&unknown).is_err(), "1013 never occurs");
    let mut truncated = sample();
    truncated.extend(token(2001, &[0, 0]));
    assert!(SpeedTree::parse(&truncated).is_err());
    let mut huge = sample();
    huge.extend(token(10002, &u32::MAX.to_le_bytes()));
    assert!(SpeedTree::parse(&huge).is_err());
    assert!(TOKEN_TABLE.windows(2).all(|pair| pair[0].0 < pair[1].0), "the table is sorted");
}
