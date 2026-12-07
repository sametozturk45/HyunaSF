//! Unit tests of `src/shared/assets/src/formats/terrain/tile_map.rs`; compiled into that module as its `tests` child.

use super::*;

/// A map of texture 3 with one raw value changed.
fn map_with(raw_x: usize, raw_y: usize, texture_number: u8) -> TileMap {
    let mut data = vec![3; RAW_SIDE * RAW_SIDE];
    data[raw_y * RAW_SIDE + raw_x] = texture_number;
    TileMap::parse(&data).unwrap()
}

#[test]
fn rejects_a_short_file_and_ignores_extra_bytes() {
    assert!(TileMap::parse(&[0; 65536]).is_err());
    // One block in the game's packs has 3 bytes too many.
    assert_eq!(TileMap::parse(&vec![0; RAW_SIDE * RAW_SIDE + 3]).unwrap().raw_values().len(), RAW_SIDE * RAW_SIDE);
}

#[test]
fn tiles_start_one_value_in_from_the_border() {
    let map = map_with(1, 1, 9);
    assert_eq!(map.texture_number(0, 0), Some(9));
    assert_eq!(map.texture_number(1, 0), Some(3));
    assert_eq!(map.texture_number(256, 0), None);
    let usage = map.texture_usage();
    assert_eq!((usage[9], usage[3], usage[0]), (1, (RAW_SIDE * RAW_SIDE - 1) as u32, 0));
}

#[test]
fn a_lower_texture_spreads_one_tile_under_higher_ones() {
    // One tile of texture 1 in a field of texture 3.
    let map = map_with(10, 10, 1);
    let alpha = map.splat_alpha(1);
    let opaque_count = alpha.iter().filter(|&&value| value == 255).count();
    assert_eq!(opaque_count, 9, "the tile and its 8 neighbours");
    assert_eq!(alpha[9 * RAW_SIDE + 9], 255);
    assert_eq!(alpha[8 * RAW_SIDE + 10], 0);

    // The higher texture does not spread under the lower one.
    let alpha = map.splat_alpha(3);
    assert_eq!(alpha[10 * RAW_SIDE + 10], 0);
    assert_eq!(alpha.iter().filter(|&&value| value == 0).count(), 1);

    // An unused texture has an empty mask.
    assert!(map.splat_alpha(2).iter().all(|&value| value == 0));
}

#[test]
fn the_uploaded_mask_is_blurred() {
    let map = map_with(10, 10, 1);
    let texture = map.splat_alpha_texture(1);
    let at = |tile_x: usize, tile_y: usize| texture[tile_y * ALPHA_TEXTURE_SIDE + tile_x];
    // Raw (10, 10) is tile (9, 9): fully inside the 3 x 3 opaque square.
    assert_eq!(at(9, 9), 255);
    // Tile (10, 9) is opaque itself, 5 of its 8 neighbours are: ((5 * 255 / 8) + 255) / 2.
    assert_eq!(at(10, 9), 207);
    // Tile (11, 9) is clear, 3 of its neighbours are opaque: (3 * 255 / 8) / 2.
    assert_eq!(at(11, 9), 47);
    assert_eq!(at(12, 9), 0);
    assert_eq!(map.splat_alpha_texture(3)[0], 255);
}
