//! Unit tests of `src/shared/assets/src/block_compressed_image.rs`; compiled into that module as its `tests` child.

use super::*;

/// A DDS file of `width` x `height` with the given four character code, announcing `announced_level_count` images
/// (`None` leaves the count's header flag out) and carrying `block_bytes` after the header.
fn dds_file(width: u32, height: u32, code: &[u8; 4], announced_level_count: Option<u32>, block_bytes: usize) -> Vec<u8> {
    let mut bytes = vec![0u8; DDS_BLOCKS_OFFSET];
    bytes[..4].copy_from_slice(b"DDS ");
    let mut put = |offset: usize, value: u32| bytes[offset..offset + 4].copy_from_slice(&value.to_le_bytes());
    put(DDS_HEADER_FLAGS_OFFSET, if announced_level_count.is_some() { DDS_HEADER_MIP_LEVEL_COUNT } else { 0 });
    put(DDS_HEIGHT_OFFSET, height);
    put(DDS_WIDTH_OFFSET, width);
    put(DDS_MIP_LEVEL_COUNT_OFFSET, announced_level_count.unwrap_or(0));
    put(DDS_PIXEL_FORMAT_FLAGS_OFFSET, DDS_PIXEL_FORMAT_FOUR_CHARACTER_CODE);
    bytes[DDS_FOUR_CHARACTER_CODE_OFFSET..DDS_FOUR_CHARACTER_CODE_OFFSET + 4].copy_from_slice(code);
    bytes.extend((0..block_bytes).map(|index| index as u8));
    bytes
}

#[test]
fn chain_length_counts_down_to_one_pixel() {
    assert_eq!([full_chain_level_count(1, 1), full_chain_level_count(4, 4), full_chain_level_count(256, 64), full_chain_level_count(5, 3)], [1, 3, 9, 3]);
}

#[test]
fn level_sizes_round_up_to_whole_blocks() {
    assert_eq!([BlockCompression::Dxt1.level_bytes(8, 4), BlockCompression::Dxt1.level_bytes(2, 1), BlockCompression::Dxt5.level_bytes(8, 8), BlockCompression::Dxt3.level_bytes(1, 1)], [16, 8, 64, 16]);
}

#[test]
fn every_announced_level_is_read() {
    // 8 x 4 DXT1: 16 + 8 + 8 + 8 bytes for 8x4, 4x2, 2x1, 1x1.
    let image = BlockCompressedImage::read(&dds_file(8, 4, b"DXT1", Some(4), 40)).unwrap();
    assert_eq!((image.width, image.height, image.compression), (8, 4, BlockCompression::Dxt1));
    let sizes: Vec<(u32, u32, usize)> = image.levels.iter().map(|level| (level.width, level.height, level.blocks.len())).collect();
    assert_eq!(sizes, [(8, 4, 16), (4, 2, 8), (2, 1, 8), (1, 1, 8)]);
    assert_eq!((image.levels[0].blocks[0], image.levels[1].blocks[0], image.levels[3].blocks[7]), (0, 16, 39), "levels follow each other in the file");
    assert!(image.has_full_chain());
}

#[test]
fn a_file_without_a_level_count_holds_one_image() {
    for announced in [None, Some(0), Some(1)] {
        let image = BlockCompressedImage::read(&dds_file(8, 8, b"DXT5", announced, 64)).unwrap();
        assert_eq!((image.levels.len(), image.compression, image.has_full_chain()), (1, BlockCompression::Dxt5, false), "{announced:?}");
    }
}

#[test]
fn a_file_cut_short_keeps_its_whole_levels() {
    let image = BlockCompressedImage::read(&dds_file(8, 8, b"DXT3", Some(4), 64 + 16 + 5)).unwrap();
    assert_eq!(image.levels.len(), 2);
    assert!(BlockCompressedImage::read(&dds_file(8, 8, b"DXT3", Some(4), 63)).is_none(), "not even the largest image is whole");
}

#[test]
fn more_levels_than_a_chain_can_have_are_ignored() {
    assert_eq!(BlockCompressedImage::read(&dds_file(4, 4, b"DXT1", Some(9), 200)).unwrap().levels.len(), 3);
}

#[test]
fn files_a_graphics_card_would_not_take_unchanged_are_refused() {
    assert!(BlockCompressedImage::read(&dds_file(5, 4, b"DXT1", None, 16)).is_none(), "a side that is not whole blocks");
    assert!(BlockCompressedImage::read(&dds_file(0, 4, b"DXT1", None, 16)).is_none());
    assert!(BlockCompressedImage::read(&dds_file(4, 4, b"DXT2", None, 16)).is_none(), "colors multiplied by alpha");
    assert!(BlockCompressedImage::read(&dds_file(4, 4, b"DX10", None, 16)).is_none());
    assert!(BlockCompressedImage::read(b"\x89PNG").is_none());
    let mut plain_pixels = dds_file(4, 4, b"DXT1", None, 64);
    plain_pixels[DDS_PIXEL_FORMAT_FLAGS_OFFSET..DDS_PIXEL_FORMAT_FLAGS_OFFSET + 4].copy_from_slice(&0x40u32.to_le_bytes());
    assert!(BlockCompressedImage::read(&plain_pixels).is_none());
    let mut cube_map = dds_file(4, 4, b"DXT1", None, 48);
    cube_map[DDS_SECOND_CAPABILITIES_OFFSET..DDS_SECOND_CAPABILITIES_OFFSET + 4].copy_from_slice(&0x200u32.to_le_bytes());
    assert!(BlockCompressedImage::read(&cube_map).is_none());
}
