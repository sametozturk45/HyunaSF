//! Textures made from decoded RGBA pixels (with an optional mip chain built on the CPU) or from block compressed
//! pixels that the graphics card stores as they are.

use thiserror::Error;

#[derive(Debug, Error, PartialEq, Eq)]
pub enum TextureError {
    #[error("doku boyutu geçersiz: {width}x{height} (en fazla {maximum_side})")]
    InvalidSize { width: u32, height: u32, maximum_side: u32 },
    #[error("doku verisi {expected} bayt olmalı, {actual} bayt geldi")]
    WrongDataLength { expected: usize, actual: usize },
    #[error("ekran kartı blok sıkıştırmalı dokuları desteklemiyor")]
    BlockCompressionUnsupported,
    #[error("blok sıkıştırmalı doku {width}x{height} tam bloklardan oluşmuyor")]
    PartialBlocks { width: u32, height: u32 },
    #[error("blok sıkıştırmalı dokunun {level_count} küçültme düzeyi olamaz (en az 1, en fazla {maximum})")]
    WrongLevelCount { level_count: usize, maximum: u32 },
}

/// How the 4x4 pixel blocks of a compressed texture are stored (the DXT1 / DXT3 / DXT5 of DDS files).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BlockCompression {
    Bc1,
    Bc2,
    Bc3,
}

impl BlockCompression {
    /// The colors are used as stored, without sRGB decoding, like those of [`GpuTexture::from_rgba8`].
    fn texture_format(self) -> wgpu::TextureFormat {
        match self {
            Self::Bc1 => wgpu::TextureFormat::Bc1RgbaUnorm,
            Self::Bc2 => wgpu::TextureFormat::Bc2RgbaUnorm,
            Self::Bc3 => wgpu::TextureFormat::Bc3RgbaUnorm,
        }
    }

    /// Bytes one 4x4 block takes.
    pub fn block_bytes(self) -> u32 {
        match self {
            Self::Bc1 => 8,
            Self::Bc2 | Self::Bc3 => 16,
        }
    }

    /// Bytes of a `width` x `height` level; a side that is not a whole number of blocks stores the next whole one.
    pub fn level_bytes(self, width: u32, height: u32) -> usize {
        width.div_ceil(BLOCK_SIDE) as usize * height.div_ceil(BLOCK_SIDE) as usize * self.block_bytes() as usize
    }
}

/// Side of the square blocks compressed textures are stored in.
const BLOCK_SIDE: u32 = 4;

/// Whether smaller copies of the texture are made for surfaces seen from far away.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MipMapping {
    /// Only the full size image (interface pictures, glyph atlases).
    Disabled,
    /// A full chain down to 1x1, each level averaged from the one above (world textures).
    Generated,
}

/// One level of a mip chain: tightly packed RGBA8 rows, top to bottom.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MipLevel {
    pub width: u32,
    pub height: u32,
    pub rgba: Vec<u8>,
}

/// The next smaller level: every pixel is the average of the (up to) 2x2 pixels it covers. Odd sizes round down, as
/// GPUs expect, and the last row / column of an odd level is left out of the average.
pub fn downsampled(level: &MipLevel) -> MipLevel {
    let (width, height) = ((level.width / 2).max(1), (level.height / 2).max(1));
    let mut rgba = Vec::with_capacity((width * height * 4) as usize);
    let source_pixel = |x: u32, y: u32| {
        let start = ((y.min(level.height - 1) * level.width + x.min(level.width - 1)) * 4) as usize;
        &level.rgba[start..start + 4]
    };
    for y in 0..height {
        for x in 0..width {
            let covered = [source_pixel(x * 2, y * 2), source_pixel(x * 2 + 1, y * 2), source_pixel(x * 2, y * 2 + 1), source_pixel(x * 2 + 1, y * 2 + 1)];
            for channel in 0..4 {
                let sum: u32 = covered.iter().map(|pixel| u32::from(pixel[channel])).sum();
                rgba.push(((sum + 2) / 4) as u8);
            }
        }
    }
    MipLevel { width, height, rgba }
}

/// The full chain starting with the image itself and ending at 1x1.
pub fn mip_chain(width: u32, height: u32, rgba: &[u8]) -> Vec<MipLevel> {
    let mut levels = vec![MipLevel { width, height, rgba: rgba.to_vec() }];
    while let Some(last) = levels.last().filter(|level| level.width > 1 || level.height > 1) {
        levels.push(downsampled(last));
    }
    levels
}

pub struct GpuTexture {
    pub texture: wgpu::Texture,
    pub view: wgpu::TextureView,
    pub width: u32,
    pub height: u32,
    /// What the pixels of every level take in GPU memory.
    pub memory_bytes: u64,
}

impl GpuTexture {
    /// Uploads `width * height` RGBA8 pixels (rows top to bottom, which is also where texture coordinate V = 0 is).
    /// The colors are used as stored, without sRGB decoding; see `GpuContext::preferred_color_format`.
    pub fn from_rgba8(device: &wgpu::Device, queue: &wgpu::Queue, label: &str, width: u32, height: u32, rgba: &[u8], mip_mapping: MipMapping) -> Result<Self, TextureError> {
        let maximum_side = device.limits().max_texture_dimension_2d;
        if width == 0 || height == 0 || width > maximum_side || height > maximum_side {
            return Err(TextureError::InvalidSize { width, height, maximum_side });
        }
        let expected = width as usize * height as usize * 4;
        if rgba.len() != expected {
            return Err(TextureError::WrongDataLength { expected, actual: rgba.len() });
        }
        let levels = match mip_mapping {
            MipMapping::Disabled => vec![MipLevel { width, height, rgba: rgba.to_vec() }],
            MipMapping::Generated => mip_chain(width, height, rgba),
        };
        let texture = device.create_texture(&wgpu::TextureDescriptor {
            label: Some(label),
            size: wgpu::Extent3d { width, height, depth_or_array_layers: 1 },
            mip_level_count: levels.len() as u32,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::Rgba8Unorm,
            usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
            view_formats: &[],
        });
        for (mip_level, level) in levels.iter().enumerate() {
            queue.write_texture(
                wgpu::TexelCopyTextureInfo { texture: &texture, mip_level: mip_level as u32, origin: wgpu::Origin3d::ZERO, aspect: wgpu::TextureAspect::All },
                &level.rgba,
                wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(level.width * 4), rows_per_image: Some(level.height) },
                wgpu::Extent3d { width: level.width, height: level.height, depth_or_array_layers: 1 },
            );
        }
        let view = texture.create_view(&wgpu::TextureViewDescriptor::default());
        let memory_bytes = levels.iter().map(|level| level.rgba.len() as u64).sum();
        Ok(Self { texture, view, width, height, memory_bytes })
    }

    /// Whether `device` takes block compressed textures ([`GpuTexture::from_block_compressed`]).
    pub fn supports_block_compression(device: &wgpu::Device) -> bool {
        device.features().contains(wgpu::Features::TEXTURE_COMPRESSION_BC)
    }

    /// Uploads a block compressed texture as it is stored: `levels[0]` holds the blocks of the `width` x `height`
    /// image (rows of blocks top to bottom), every further level those of the image half as wide and high. The
    /// chain may stop early; the texture then has only the levels given.
    pub fn from_block_compressed(device: &wgpu::Device, queue: &wgpu::Queue, label: &str, width: u32, height: u32, compression: BlockCompression, levels: &[&[u8]]) -> Result<Self, TextureError> {
        if !Self::supports_block_compression(device) {
            return Err(TextureError::BlockCompressionUnsupported);
        }
        let maximum_side = device.limits().max_texture_dimension_2d;
        if width == 0 || height == 0 || width > maximum_side || height > maximum_side {
            return Err(TextureError::InvalidSize { width, height, maximum_side });
        }
        if !width.is_multiple_of(BLOCK_SIDE) || !height.is_multiple_of(BLOCK_SIDE) {
            return Err(TextureError::PartialBlocks { width, height });
        }
        let maximum_level_count = wgpu::Extent3d { width, height, depth_or_array_layers: 1 }.max_mips(wgpu::TextureDimension::D2);
        if levels.is_empty() || levels.len() as u32 > maximum_level_count {
            return Err(TextureError::WrongLevelCount { level_count: levels.len(), maximum: maximum_level_count });
        }
        let level_size = |level: usize| ((width >> level).max(1), (height >> level).max(1));
        for (level, blocks) in levels.iter().enumerate() {
            let (level_width, level_height) = level_size(level);
            let expected = compression.level_bytes(level_width, level_height);
            if blocks.len() != expected {
                return Err(TextureError::WrongDataLength { expected, actual: blocks.len() });
            }
        }
        let format = compression.texture_format();
        let texture = device.create_texture(&wgpu::TextureDescriptor {
            label: Some(label),
            size: wgpu::Extent3d { width, height, depth_or_array_layers: 1 },
            mip_level_count: levels.len() as u32,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format,
            usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
            view_formats: &[],
        });
        for (level, blocks) in levels.iter().enumerate() {
            let (level_width, level_height) = level_size(level);
            // Levels smaller than a block are still stored as one whole block; the copy covers that stored size.
            let stored_size = wgpu::Extent3d { width: level_width, height: level_height, depth_or_array_layers: 1 }.physical_size(format);
            queue.write_texture(
                wgpu::TexelCopyTextureInfo { texture: &texture, mip_level: level as u32, origin: wgpu::Origin3d::ZERO, aspect: wgpu::TextureAspect::All },
                blocks,
                wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(stored_size.width / BLOCK_SIDE * compression.block_bytes()), rows_per_image: Some(stored_size.height / BLOCK_SIDE) },
                stored_size,
            );
        }
        let view = texture.create_view(&wgpu::TextureViewDescriptor::default());
        let memory_bytes = levels.iter().map(|blocks| blocks.len() as u64).sum();
        Ok(Self { texture, view, width, height, memory_bytes })
    }

    /// A 1x1 texture of one color, for surfaces whose texture is missing.
    pub fn solid_color(device: &wgpu::Device, queue: &wgpu::Queue, label: &str, rgba: [u8; 4]) -> Self {
        Self::from_rgba8(device, queue, label, 1, 1, &rgba, MipMapping::Disabled).expect("a 1x1 texture is always valid")
    }
}

#[cfg(test)]
#[path = "../../../../tests/unit/client/render/texture.rs"]
mod tests;
