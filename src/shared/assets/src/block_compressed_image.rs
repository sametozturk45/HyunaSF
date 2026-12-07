//! Reading a block compressed DDS file (DXT1 / DXT3 / DXT5) without decoding it: the blocks are exactly what a
//! graphics card stores, so they can be uploaded as they are and stay four to eight times smaller in GPU memory
//! than the RGBA pixels [`DecodedImage`](crate::decoded_image::DecodedImage) would give. The client does the same
//! through DirectX (`EterLib/GrpImageTexture.cpp` keeps the file's format).
//!
//! Only files a graphics card accepts unchanged are read here; everything else (plain pixel DDS files, sizes that
//! are not whole blocks, cube maps) is left to the decoding path.

/// Size of a DDS file's magic number plus header; the blocks of the largest image follow.
const DDS_BLOCKS_OFFSET: usize = 128;
const DDS_HEADER_FLAGS_OFFSET: usize = 8;
const DDS_HEIGHT_OFFSET: usize = 12;
const DDS_WIDTH_OFFSET: usize = 16;
const DDS_MIP_LEVEL_COUNT_OFFSET: usize = 28;
const DDS_PIXEL_FORMAT_FLAGS_OFFSET: usize = 80;
const DDS_FOUR_CHARACTER_CODE_OFFSET: usize = 84;
const DDS_SECOND_CAPABILITIES_OFFSET: usize = 112;
/// Header flag: the mip level count field is filled in (`DDSD_MIPMAPCOUNT`).
const DDS_HEADER_MIP_LEVEL_COUNT: u32 = 0x2_0000;
/// Pixel format flag: the pixels are compressed, the four character code names how (`DDPF_FOURCC`).
const DDS_PIXEL_FORMAT_FOUR_CHARACTER_CODE: u32 = 0x4;
/// Second capability flags of files that hold more than one flat picture: `DDSCAPS2_CUBEMAP | DDSCAPS2_VOLUME`.
const DDS_CUBE_MAP_OR_VOLUME: u32 = 0x200 | 0x20_0000;

/// Side of the square blocks the pixels are stored in.
pub const BLOCK_SIDE: u32 = 4;

/// How the 4x4 pixel blocks of a file are stored.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BlockCompression {
    /// Two 5:6:5 colors and sixteen 2 bit choices between them; a block may have see-through pixels.
    Dxt1,
    /// DXT1 colors plus sixteen 4 bit alpha values.
    Dxt3,
    /// DXT1 colors plus two alpha values and sixteen 3 bit choices between them.
    Dxt5,
}

impl BlockCompression {
    fn from_four_character_code(code: &[u8]) -> Option<Self> {
        match code {
            b"DXT1" => Some(Self::Dxt1),
            b"DXT3" => Some(Self::Dxt3),
            b"DXT5" => Some(Self::Dxt5),
            // DXT2 / DXT4 (colors multiplied by alpha beforehand) and the newer `DX10` header are decoded instead.
            _ => None,
        }
    }

    /// Bytes one 4x4 block takes.
    pub fn block_bytes(self) -> usize {
        match self {
            Self::Dxt1 => 8,
            Self::Dxt3 | Self::Dxt5 => 16,
        }
    }

    /// Bytes of a `width` x `height` image; a side that is not a whole number of blocks stores the next whole one.
    pub fn level_bytes(self, width: u32, height: u32) -> usize {
        width.div_ceil(BLOCK_SIDE) as usize * height.div_ceil(BLOCK_SIDE) as usize * self.block_bytes()
    }
}

/// One image of a mip chain: its blocks row by row, top to bottom.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BlockCompressedLevel {
    pub width: u32,
    pub height: u32,
    pub blocks: Vec<u8>,
}

/// A block compressed picture with the smaller copies its file carries.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BlockCompressedImage {
    pub width: u32,
    pub height: u32,
    pub compression: BlockCompression,
    /// The full size image first, each following level half the side of the one before (never below one pixel).
    /// At least one; as many as the file both announces and really holds.
    pub levels: Vec<BlockCompressedLevel>,
}

impl BlockCompressedImage {
    /// The picture of the DDS file `bytes`; `None` when the file is not a flat DXT1 / DXT3 / DXT5 picture whose
    /// sides are whole blocks, or when not even its largest image is complete.
    pub fn read(bytes: &[u8]) -> Option<Self> {
        if !bytes.starts_with(b"DDS ") {
            return None;
        }
        let word = |offset: usize| bytes.get(offset..offset + 4).map(|word| u32::from_le_bytes(word.try_into().expect("the range is four bytes long")));
        if word(DDS_PIXEL_FORMAT_FLAGS_OFFSET)? & DDS_PIXEL_FORMAT_FOUR_CHARACTER_CODE == 0 || word(DDS_SECOND_CAPABILITIES_OFFSET)? & DDS_CUBE_MAP_OR_VOLUME != 0 {
            return None;
        }
        let compression = BlockCompression::from_four_character_code(bytes.get(DDS_FOUR_CHARACTER_CODE_OFFSET..DDS_FOUR_CHARACTER_CODE_OFFSET + 4)?)?;
        let (width, height) = (word(DDS_WIDTH_OFFSET)?, word(DDS_HEIGHT_OFFSET)?);
        if width == 0 || height == 0 || !width.is_multiple_of(BLOCK_SIDE) || !height.is_multiple_of(BLOCK_SIDE) {
            return None;
        }
        // Some files leave the count at zero or do not set its flag; they hold the one image.
        let announced_level_count = if word(DDS_HEADER_FLAGS_OFFSET)? & DDS_HEADER_MIP_LEVEL_COUNT != 0 { word(DDS_MIP_LEVEL_COUNT_OFFSET)?.max(1) } else { 1 };
        let level_count = announced_level_count.min(full_chain_level_count(width, height));

        let mut levels = Vec::with_capacity(level_count as usize);
        let mut offset = DDS_BLOCKS_OFFSET;
        for level in 0..level_count {
            let (level_width, level_height) = ((width >> level).max(1), (height >> level).max(1));
            let end = offset.checked_add(compression.level_bytes(level_width, level_height))?;
            // A file cut short keeps the levels that are whole.
            let Some(blocks) = bytes.get(offset..end) else { break };
            levels.push(BlockCompressedLevel { width: level_width, height: level_height, blocks: blocks.to_vec() });
            offset = end;
        }
        (!levels.is_empty()).then_some(Self { width, height, compression, levels })
    }

    /// Whether the levels go all the way down to one pixel, so that the picture can be drawn at any distance
    /// without flickering.
    pub fn has_full_chain(&self) -> bool {
        self.levels.len() as u32 == full_chain_level_count(self.width, self.height)
    }
}

/// Number of images in a chain from `width` x `height` down to 1 x 1.
pub fn full_chain_level_count(width: u32, height: u32) -> u32 {
    u32::BITS - width.max(height).max(1).leading_zeros()
}

#[cfg(test)]
#[path = "../../../../tests/unit/shared/assets/block_compressed_image.rs"]
mod tests;
