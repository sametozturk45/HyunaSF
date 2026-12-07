//! Decoding the image formats found in the client packs (TGA, DDS with DXT1/3/5, PNG, JPEG, BMP) into RGBA pixels.
//! The client does this with DirectX (`EterLib/GrpImageTexture.cpp`, `D3DXCreateTextureFromFileInMemoryEx`); here the
//! pure Rust `image` crate does the work.

use std::borrow::Cow;

use anyhow::{Context, Result, bail};
use image::ImageFormat;

/// Where the `dwFlags` field of a DDS header starts (after the magic number and the header size).
const DDS_HEADER_FLAGS_OFFSET: usize = 8;
/// The flags every DDS header must carry: `DDSD_CAPS | DDSD_HEIGHT | DDSD_WIDTH | DDSD_PIXELFORMAT`.
const DDS_REQUIRED_HEADER_FLAGS: u32 = 0x1 | 0x2 | 0x4 | 0x1000;

/// Some of the client's files (the map editor's `shadowmap.dds`) leave out header flags that the format requires.
/// DirectX reads them anyway because the fields those flags announce are filled in; the `image` crate refuses them.
/// Returns the file with the required flags set, borrowed when nothing had to change.
fn with_required_dds_header_flags(bytes: &[u8]) -> Cow<'_, [u8]> {
    let Some(flag_bytes) = bytes.get(DDS_HEADER_FLAGS_OFFSET..DDS_HEADER_FLAGS_OFFSET + 4) else {
        return Cow::Borrowed(bytes);
    };
    let flags = u32::from_le_bytes(flag_bytes.try_into().expect("the range is four bytes long"));
    if flags & DDS_REQUIRED_HEADER_FLAGS == DDS_REQUIRED_HEADER_FLAGS {
        return Cow::Borrowed(bytes);
    }
    let mut repaired = bytes.to_vec();
    repaired[DDS_HEADER_FLAGS_OFFSET..DDS_HEADER_FLAGS_OFFSET + 4].copy_from_slice(&(flags | DDS_REQUIRED_HEADER_FLAGS).to_le_bytes());
    Cow::Owned(repaired)
}

/// Size of a DDS file's magic number plus header; the pixels of the first (largest) image follow.
const DDS_PIXELS_OFFSET: usize = 128;
const DDS_HEIGHT_OFFSET: usize = 12;
const DDS_WIDTH_OFFSET: usize = 16;
const DDS_PIXEL_FORMAT_FLAGS_OFFSET: usize = 80;
const DDS_BITS_PER_PIXEL_OFFSET: usize = 88;
/// Red, green, blue and alpha bit masks follow each other from here.
const DDS_CHANNEL_MASKS_OFFSET: usize = 92;
/// Pixel format flags: the alpha mask is valid, the pixels are compressed (FourCC), the pixels are plain RGB.
const DDS_PIXEL_FORMAT_ALPHA: u32 = 0x1;
const DDS_PIXEL_FORMAT_FOURCC: u32 = 0x4;
const DDS_PIXEL_FORMAT_RGB: u32 = 0x40;

/// One channel of a plain RGB pixel, widened to eight bits: the masked bits as a share of the mask's largest value.
fn masked_channel(pixel: u32, mask: u32) -> u8 {
    let largest = mask >> mask.trailing_zeros();
    (u64::from((pixel & mask) >> mask.trailing_zeros()) * 255 / u64::from(largest)) as u8
}

/// Decodes a DDS file whose pixels are stored plainly (not block compressed), in any bit layout its masks describe:
/// the tree leaf atlases are 16 bit A4R4G4B4, which the `image` crate (block compressed files only) refuses.
/// `None` when the file is not of this kind or is cut short.
fn decode_uncompressed_dds(bytes: &[u8]) -> Option<DecodedImage> {
    let word = |offset: usize| bytes.get(offset..offset + 4).map(|word| u32::from_le_bytes(word.try_into().expect("the range is four bytes long")));
    let pixel_format_flags = word(DDS_PIXEL_FORMAT_FLAGS_OFFSET)?;
    if pixel_format_flags & DDS_PIXEL_FORMAT_FOURCC != 0 || pixel_format_flags & DDS_PIXEL_FORMAT_RGB == 0 {
        return None;
    }
    let (width, height, bits_per_pixel) = (word(DDS_WIDTH_OFFSET)?, word(DDS_HEIGHT_OFFSET)?, word(DDS_BITS_PER_PIXEL_OFFSET)?);
    let bytes_per_pixel = match bits_per_pixel {
        16 | 24 | 32 => (bits_per_pixel / 8) as usize,
        _ => return None,
    };
    let masks: [u32; 4] = [word(DDS_CHANNEL_MASKS_OFFSET)?, word(DDS_CHANNEL_MASKS_OFFSET + 4)?, word(DDS_CHANNEL_MASKS_OFFSET + 8)?, word(DDS_CHANNEL_MASKS_OFFSET + 12)?];
    let has_alpha = pixel_format_flags & DDS_PIXEL_FORMAT_ALPHA != 0 && masks[3] != 0;
    let pixel_count = (width as usize).checked_mul(height as usize)?;
    let pixels = bytes.get(DDS_PIXELS_OFFSET..DDS_PIXELS_OFFSET.checked_add(pixel_count.checked_mul(bytes_per_pixel)?)?)?;
    let mut rgba = Vec::with_capacity(pixel_count * 4);
    for pixel_bytes in pixels.chunks_exact(bytes_per_pixel) {
        let pixel = pixel_bytes.iter().rev().fold(0u32, |pixel, byte| pixel << 8 | u32::from(*byte));
        for (channel, mask) in masks.iter().enumerate() {
            rgba.push(match (channel, *mask) {
                (3, _) if !has_alpha => u8::MAX,
                (_, 0) => 0,
                (_, mask) => masked_channel(pixel, mask),
            });
        }
    }
    Some(DecodedImage { width, height, rgba })
}

/// Side of the square blocks a compressed DDS file stores its pixels in.
const DDS_BLOCK_SIDE: u32 = 4;

/// A block compressed DDS file stores whole blocks, so a picture whose width or height is not a multiple of the
/// block side (interface pictures like 180 x 187) carries the pixels of the next multiple. DirectX reads such
/// files; the `image` crate refuses their size. Returns the file with its header rounded up to whole blocks,
/// together with the real width and height to cut the decoded picture back to; `None` when nothing has to change.
fn with_whole_dds_blocks(bytes: &[u8]) -> Option<(Vec<u8>, u32, u32)> {
    let word = |offset: usize| bytes.get(offset..offset + 4).map(|word| u32::from_le_bytes(word.try_into().expect("the range is four bytes long")));
    if word(DDS_PIXEL_FORMAT_FLAGS_OFFSET)? & DDS_PIXEL_FORMAT_FOURCC == 0 {
        return None;
    }
    let (width, height) = (word(DDS_WIDTH_OFFSET)?, word(DDS_HEIGHT_OFFSET)?);
    let (padded_width, padded_height) = (width.checked_next_multiple_of(DDS_BLOCK_SIDE)?, height.checked_next_multiple_of(DDS_BLOCK_SIDE)?);
    if (padded_width, padded_height) == (width, height) {
        return None;
    }
    let mut padded = bytes.to_vec();
    padded[DDS_WIDTH_OFFSET..DDS_WIDTH_OFFSET + 4].copy_from_slice(&padded_width.to_le_bytes());
    padded[DDS_HEIGHT_OFFSET..DDS_HEIGHT_OFFSET + 4].copy_from_slice(&padded_height.to_le_bytes());
    Some((padded, width, height))
}

/// An image as 8 bit RGBA, rows top to bottom.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DecodedImage {
    pub width: u32,
    pub height: u32,
    /// `width * height * 4` bytes.
    pub rgba: Vec<u8>,
}

impl DecodedImage {
    /// Decodes `bytes`; `path` only supplies the extension that selects the format (TGA has no magic number).
    pub fn decode(bytes: &[u8], path: &str) -> Result<Self> {
        let extension = path.rsplit('.').next().unwrap_or_default().to_ascii_lowercase();
        let format = if bytes.starts_with(b"DDS ") {
            ImageFormat::Dds
        } else if bytes.starts_with(b"\x89PNG") {
            ImageFormat::Png
        } else if bytes.starts_with(b"\xFF\xD8") {
            ImageFormat::Jpeg
        } else if bytes.starts_with(b"BM") && extension == "bmp" {
            ImageFormat::Bmp
        } else {
            match extension.as_str() {
                "tga" | "dds" | "png" | "jpg" | "jpeg" | "bmp" => ImageFormat::Tga,
                other => bail!("'{other}' uzantılı görsel biçimi desteklenmiyor"),
            }
        };
        if format == ImageFormat::Dds && let Some(image) = decode_uncompressed_dds(bytes) {
            return Ok(image);
        }
        let bytes = if format == ImageFormat::Dds { with_required_dds_header_flags(bytes) } else { Cow::Borrowed(bytes) };
        let whole_blocks = if format == ImageFormat::Dds { with_whole_dds_blocks(&bytes) } else { None };
        let (bytes, real_size) = match whole_blocks {
            Some((padded, width, height)) => (Cow::Owned(padded), Some((width, height))),
            None => (bytes, None),
        };
        let image = image::load_from_memory_with_format(&bytes, format).with_context(|| format!("'{path}' görseli çözülemedi"))?.into_rgba8();
        let decoded = Self { width: image.width(), height: image.height(), rgba: image.into_raw() };
        Ok(match real_size {
            Some((width, height)) => decoded.cropped(0, 0, width, height),
            None => decoded,
        })
    }

    /// The rectangle `[left, right) x [top, bottom)`, clamped to the image.
    pub fn cropped(&self, left: u32, top: u32, right: u32, bottom: u32) -> Self {
        let right = right.min(self.width);
        let bottom = bottom.min(self.height);
        let left = left.min(right);
        let top = top.min(bottom);
        let (width, height) = (right - left, bottom - top);
        let mut rgba = Vec::with_capacity((width * height * 4) as usize);
        for row in top..bottom {
            let start = ((row * self.width + left) * 4) as usize;
            rgba.extend_from_slice(&self.rgba[start..start + (width * 4) as usize]);
        }
        Self { width, height, rgba }
    }
}

#[cfg(test)]
#[path = "../../../../tests/unit/shared/assets/decoded_image.rs"]
mod tests;
