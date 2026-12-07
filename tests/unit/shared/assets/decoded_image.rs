//! Unit tests of `src/shared/assets/src/decoded_image.rs`; compiled into that module as its `tests` child.

use super::*;

/// A DDS file of plain pixels: 2x1, `bits_per_pixel` wide, with the given channel masks and pixel bytes.
fn uncompressed_dds(bits_per_pixel: u32, pixel_format_flags: u32, masks: [u32; 4], pixels: &[u8]) -> Vec<u8> {
    let mut bytes = vec![0u8; DDS_PIXELS_OFFSET];
    bytes[..4].copy_from_slice(b"DDS ");
    let mut put = |offset: usize, value: u32| bytes[offset..offset + 4].copy_from_slice(&value.to_le_bytes());
    put(DDS_HEADER_FLAGS_OFFSET, DDS_REQUIRED_HEADER_FLAGS);
    put(DDS_HEIGHT_OFFSET, 1);
    put(DDS_WIDTH_OFFSET, 2);
    put(DDS_PIXEL_FORMAT_FLAGS_OFFSET, pixel_format_flags);
    put(DDS_BITS_PER_PIXEL_OFFSET, bits_per_pixel);
    for (index, mask) in masks.into_iter().enumerate() {
        put(DDS_CHANNEL_MASKS_OFFSET + index * 4, mask);
    }
    bytes.extend_from_slice(pixels);
    bytes
}

#[test]
fn a_block_compressed_dds_of_any_size_is_read_and_cut_to_its_size() {
    // A 5 x 3 DXT1 file: two blocks side by side, each one plain color (both palette colors equal, indices 0).
    let mut file = vec![0u8; DDS_PIXELS_OFFSET];
    file[..4].copy_from_slice(b"DDS ");
    file[4..8].copy_from_slice(&124u32.to_le_bytes());
    file[DDS_HEADER_FLAGS_OFFSET..DDS_HEADER_FLAGS_OFFSET + 4].copy_from_slice(&DDS_REQUIRED_HEADER_FLAGS.to_le_bytes());
    file[DDS_HEIGHT_OFFSET..DDS_HEIGHT_OFFSET + 4].copy_from_slice(&3u32.to_le_bytes());
    file[DDS_WIDTH_OFFSET..DDS_WIDTH_OFFSET + 4].copy_from_slice(&5u32.to_le_bytes());
    file[76..80].copy_from_slice(&32u32.to_le_bytes());
    file[DDS_PIXEL_FORMAT_FLAGS_OFFSET..DDS_PIXEL_FORMAT_FLAGS_OFFSET + 4].copy_from_slice(&DDS_PIXEL_FORMAT_FOURCC.to_le_bytes());
    file[84..88].copy_from_slice(b"DXT1");
    let (red, blue) = (0xF800u16.to_le_bytes(), 0x001Fu16.to_le_bytes());
    file.extend_from_slice(&[red[0], red[1], red[0], red[1], 0, 0, 0, 0, blue[0], blue[1], blue[0], blue[1], 0, 0, 0, 0]);
    let image = DecodedImage::decode(&file, "sample.dds").unwrap();
    assert_eq!((image.width, image.height, image.rgba.len()), (5, 3, 5 * 3 * 4));
    assert_eq!((&image.rgba[..4], &image.rgba[16..20]), (&[255, 0, 0, 255][..], &[0, 0, 255, 255][..]));
    assert!(with_whole_dds_blocks(&with_whole_dds_blocks(&file).unwrap().0).is_none(), "whole blocks need no change");
}

#[test]
fn uncompressed_dds_pixels_are_read_through_their_masks() {
    // A4R4G4B4, as the tree leaf atlases: 0xF80F = opaque, red 8/15, green 0, blue full; 0x0F00 = see-through red.
    let atlas = uncompressed_dds(16, DDS_PIXEL_FORMAT_RGB | DDS_PIXEL_FORMAT_ALPHA, [0x0F00, 0x00F0, 0x000F, 0xF000], &[0x0F, 0xF8, 0x00, 0x0F]);
    let image = DecodedImage::decode(&atlas, "d:/ymir work/tree/compositemap.dds").unwrap();
    assert_eq!((image.width, image.height), (2, 1));
    assert_eq!(image.rgba, [136, 0, 255, 255, 255, 0, 0, 0]);
    // X8R8G8B8: the fourth byte is padding, the image is opaque.
    let opaque = uncompressed_dds(32, DDS_PIXEL_FORMAT_RGB, [0x00FF_0000, 0x0000_FF00, 0x0000_00FF, 0], &[3, 2, 1, 77, 6, 5, 4, 0]);
    assert_eq!(DecodedImage::decode(&opaque, "a.dds").unwrap().rgba, [1, 2, 3, 255, 4, 5, 6, 255]);
    // Cut short: not decoded here (and refused by the general decoder).
    assert!(decode_uncompressed_dds(&atlas[..atlas.len() - 1]).is_none());
    assert!(decode_uncompressed_dds(&uncompressed_dds(16, DDS_PIXEL_FORMAT_FOURCC, [0; 4], &[0; 4])).is_none());
}

/// An uncompressed 32 bit TGA of 2x2 pixels, top-left origin.
fn sample_tga() -> Vec<u8> {
    let mut bytes = vec![0, 0, 2, 0, 0, 0, 0, 0, 0, 0, 0, 0, 2, 0, 2, 0, 32, 0x28];
    // Pixels are stored BGRA.
    for pixel in [[0, 0, 255, 255], [0, 255, 0, 255], [255, 0, 0, 255], [9, 8, 7, 128]] {
        bytes.extend_from_slice(&pixel);
    }
    bytes
}

/// A 4x4 DXT1 file whose header flags are `flags`; its single block is solid white.
fn sample_dds(flags: u32) -> Vec<u8> {
    let mut header = [0u32; 31];
    header[0] = 124; // header size
    header[1] = flags;
    header[2] = 4; // height
    header[3] = 4; // width
    header[18] = 32; // pixel format size
    header[19] = 0x4; // DDPF_FOURCC
    header[20] = u32::from_le_bytes(*b"DXT1");
    header[26] = 0x1000; // DDSCAPS_TEXTURE
    let mut bytes = b"DDS ".to_vec();
    bytes.extend(header.iter().flat_map(|field| field.to_le_bytes()));
    bytes.extend_from_slice(&[0xFF, 0xFF, 0xFF, 0xFF, 0, 0, 0, 0]);
    bytes
}

#[test]
fn dds_with_incomplete_header_flags_is_decoded() {
    // Only DDSD_LINEARSIZE, as the map editor writes `shadowmap.dds`.
    let image = DecodedImage::decode(&sample_dds(0x0008_0000), "shadowmap.dds").unwrap();
    assert_eq!((image.width, image.height), (4, 4));
    assert_eq!(&image.rgba[..4], [255, 255, 255, 255]);
}

#[test]
fn complete_dds_header_flags_are_left_alone() {
    let complete = sample_dds(DDS_REQUIRED_HEADER_FLAGS | 0x0008_0000);
    assert!(matches!(with_required_dds_header_flags(&complete), Cow::Borrowed(_)));
    assert!(matches!(with_required_dds_header_flags(b"DDS "), Cow::Borrowed(_)));
}

#[test]
fn tga_is_decoded_by_extension() {
    let image = DecodedImage::decode(&sample_tga(), "icon/item/a.TGA").unwrap();
    assert_eq!((image.width, image.height), (2, 2));
    assert_eq!(&image.rgba[..8], [255, 0, 0, 255, 0, 255, 0, 255]);
    assert_eq!(&image.rgba[12..], [7, 8, 9, 128]);
    assert!(DecodedImage::decode(&sample_tga(), "a.gr2").is_err());
    assert!(DecodedImage::decode(b"not an image", "a.tga").is_err());
}

#[test]
fn crop_is_clamped() {
    let image = DecodedImage::decode(&sample_tga(), "a.tga").unwrap();
    let cropped = image.cropped(1, 0, 5, 1);
    assert_eq!((cropped.width, cropped.height), (1, 1));
    assert_eq!(cropped.rgba, [0, 255, 0, 255]);
    assert_eq!(image.cropped(3, 3, 9, 9).rgba.len(), 0);
}
