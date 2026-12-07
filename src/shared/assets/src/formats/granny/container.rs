//! The container level of a Granny file: magic, header, section table, section data and pointer fix-ups.
//! Structure names follow `granny2.h` (`granny_grn_file_magic_value`, `granny_grn_file_header`, `granny_grn_section`,
//! `granny_grn_pointer_fixup`).
//!
//! ```text
//! magic        16 bytes magic value (one per revision and pointer size), u32 header_size, u32 header_format, 8 reserved bytes
//! header       u32 version (6 or 7), u32 total_size, u32 crc, u32 section_array_offset (from the header start),
//!              u32 section_count, reference root_object_type, reference root_object, u32 type_tag, extra tags
//! section[n]   u32 compression (0 none, 1 Oodle0, 2 Oodle1, 3 BitKnit1, 4 BitKnit2), u32 data_offset, u32 data_size, u32 expanded_size,
//!              u32 alignment, u32 first_16bit, u32 first_8bit, u32 fixup_offset, u32 fixup_count,
//!              u32 marshalling_offset, u32 marshalling_count
//! fixup        u32 offset_in_section, reference target        (a pointer at that offset points to the target)
//!              BitKnit sections store their fix-up table compressed too: u32 compressed size, BitKnit stream
//! reference    u32 section, u32 offset
//! ```
//! The sections are expanded one after another into a single image; a pointer is identified by the image address it
//! is stored at, and resolved through the fix-up table (the bytes stored in the file at that place are meaningless).

use std::collections::HashMap;

use super::GrannyError;
use super::{bitknit, oodle1};

/// Magic of little endian, 32 bit files of format revision 6 (Granny 2.0 - 2.8).
const MAGIC_REVISION_6: [u8; 16] = [0xB8, 0x67, 0xB0, 0xCA, 0xF8, 0x6D, 0xB1, 0x0F, 0x84, 0x72, 0x8C, 0x7E, 0x5E, 0x19, 0x00, 0x1E];
/// Magic of little endian, 32 bit files of format revision 7 (Granny 2.9+).
const MAGIC_REVISION_7: [u8; 16] = [0x29, 0xDE, 0x6C, 0xC0, 0xBA, 0xA4, 0x53, 0x2B, 0x25, 0xF5, 0xB7, 0xA5, 0xF6, 0x66, 0xE2, 0xEE];
/// Magic of little endian, 64 bit files of format revision 7 (139 files of the game, e.g. `monster/halloween_barrel`).
const MAGIC_REVISION_7_64_BIT: [u8; 16] = [0xE5, 0x9B, 0x49, 0x5E, 0x6F, 0x63, 0x1F, 0x14, 0x1E, 0x13, 0xEB, 0xA9, 0x90, 0xBE, 0xED, 0xC4];
const MAGIC_BLOCK_SIZE: usize = 32;
const SECTION_RECORD_SIZE: usize = 44;
const FIXUP_RECORD_SIZE: usize = 12;
/// Upper bound for one expanded section (a guard against damaged headers).
const MAXIMUM_SECTION_SIZE: usize = 512 * 1024 * 1024;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SectionCompression {
    None,
    Oodle0,
    Oodle1,
    /// BitKnit 1 and 2 share the stream format (section types 3 and 4).
    BitKnit1,
    BitKnit2,
    Other(u32),
}

impl SectionCompression {
    fn from_code(code: u32) -> Self {
        match code {
            0 => Self::None,
            1 => Self::Oodle0,
            2 => Self::Oodle1,
            3 => Self::BitKnit1,
            4 => Self::BitKnit2,
            other => Self::Other(other),
        }
    }

    fn is_bitknit(self) -> bool {
        matches!(self, Self::BitKnit1 | Self::BitKnit2)
    }
}

/// One row of the section table.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SectionInfo {
    pub compression: SectionCompression,
    pub stored_size: usize,
    pub expanded_size: usize,
    pub fixup_count: usize,
}

/// A Granny file expanded into one memory image with resolved pointers.
#[derive(Debug, Clone)]
pub struct GrannyFile {
    /// Format revision from the header (6 or 7).
    pub revision: u32,
    /// Version tag of the type descriptions (`GrannyCurrentGRNStandardTag` of the exporter).
    pub type_tag: u32,
    /// Size of a pointer inside the image: 4 (32 bit files) or 8 (64 bit files).
    pointer_size: usize,
    pub sections: Vec<SectionInfo>,
    image: Vec<u8>,
    /// Image address of a pointer field -> image address it points to.
    pointers: HashMap<usize, usize>,
    /// Image address of the root object's type description.
    pub root_type_address: usize,
    /// Image address of the root object.
    pub root_object_address: usize,
}

fn read_u32(bytes: &[u8], offset: usize) -> Option<u32> {
    let end = offset.checked_add(4)?;
    bytes.get(offset..end).map(|word| u32::from_le_bytes([word[0], word[1], word[2], word[3]]))
}

/// The fix-up records of a section: stored as they are, or (BitKnit sections) as a compressed size followed by a
/// BitKnit stream.
fn fixup_table(bytes: &[u8], compression: SectionCompression, offset: usize, count: usize) -> Result<std::borrow::Cow<'_, [u8]>, GrannyError> {
    let truncated = || GrannyError::new("model dosyası eksik (kesilmiş)");
    let expanded_size = count.checked_mul(FIXUP_RECORD_SIZE).filter(|size| *size <= MAXIMUM_SECTION_SIZE).ok_or_else(|| GrannyError::new("model dosyasının bölüm tablosu bozuk"))?;
    if !compression.is_bitknit() {
        return bytes.get(offset..offset.saturating_add(expanded_size)).map(std::borrow::Cow::Borrowed).ok_or_else(truncated);
    }
    let compressed_size = read_u32(bytes, offset).ok_or_else(truncated)? as usize;
    let compressed = bytes.get(offset + 4..(offset + 4).saturating_add(compressed_size)).ok_or_else(truncated)?;
    let expanded = bitknit::decompress(compressed, expanded_size).map_err(|error| GrannyError::new(format!("model işaretçi tablosu açılamadı: {error}")))?;
    Ok(std::borrow::Cow::Owned(expanded))
}

impl GrannyFile {
    pub fn parse(bytes: &[u8]) -> Result<Self, GrannyError> {
        let truncated = || GrannyError::new("model dosyası eksik (kesilmiş)");
        let magic = bytes.get(..16).ok_or_else(truncated)?;
        let pointer_size = if magic == MAGIC_REVISION_6 || magic == MAGIC_REVISION_7 {
            4
        } else if magic == MAGIC_REVISION_7_64_BIT {
            8
        } else {
            return Err(GrannyError::new("dosya desteklenen bir Granny modeli değil (bilinmeyen imza ya da big endian)"));
        };
        let header = bytes.get(MAGIC_BLOCK_SIZE..).ok_or_else(truncated)?;
        let word = |offset: usize| read_u32(header, offset).map(|value| value as usize).ok_or_else(truncated);
        let revision = word(0)? as u32;
        if revision != 6 && revision != 7 {
            return Err(GrannyError::new(format!("Granny dosya sürümü {revision} desteklenmiyor (6 ve 7 okunur)")));
        }
        let section_array_offset = word(12)?;
        let section_count = word(16)?;
        let (root_type_section, root_type_offset) = (word(20)?, word(24)?);
        let (root_object_section, root_object_offset) = (word(28)?, word(32)?);
        let type_tag = word(36)? as u32;
        if section_count > 64 {
            return Err(GrannyError::new("model dosyasının bölüm tablosu bozuk"));
        }

        struct RawSection {
            info: SectionInfo,
            data_offset: usize,
            first_16bit: usize,
            first_8bit: usize,
            fixup_offset: usize,
        }
        let mut raw_sections = Vec::with_capacity(section_count);
        for index in 0..section_count {
            let record = section_array_offset + index * SECTION_RECORD_SIZE;
            let field = |position: usize| word(record + position * 4);
            let compression = SectionCompression::from_code(field(0)? as u32);
            let info = SectionInfo { compression, stored_size: field(2)?, expanded_size: field(3)?, fixup_count: field(8)? };
            if info.expanded_size > MAXIMUM_SECTION_SIZE {
                return Err(GrannyError::new("model dosyasının bölüm tablosu bozuk"));
            }
            raw_sections.push(RawSection { info, data_offset: field(1)?, first_16bit: field(5)?, first_8bit: field(6)?, fixup_offset: field(7)? });
        }

        // Expand every section into the image.
        let mut image = Vec::with_capacity(raw_sections.iter().map(|section| section.info.expanded_size).sum());
        let mut section_bases = Vec::with_capacity(section_count);
        for section in &raw_sections {
            section_bases.push(image.len());
            if section.info.expanded_size == 0 {
                continue;
            }
            let stored = bytes.get(section.data_offset..section.data_offset.saturating_add(section.info.stored_size)).ok_or_else(truncated)?;
            match section.info.compression {
                SectionCompression::None => image.extend_from_slice(stored.get(..section.info.expanded_size).ok_or_else(truncated)?),
                SectionCompression::Oodle0 | SectionCompression::Oodle1 => {
                    let expanded = oodle1::decompress(stored, section.info.expanded_size, section.first_16bit, section.first_8bit).map_err(|error| GrannyError::new(format!("model verisi açılamadı: {error}")))?;
                    image.extend_from_slice(&expanded);
                }
                SectionCompression::BitKnit1 | SectionCompression::BitKnit2 => {
                    let expanded = bitknit::decompress(stored, section.info.expanded_size).map_err(|error| GrannyError::new(format!("model verisi açılamadı: {error}")))?;
                    image.extend_from_slice(&expanded);
                }
                SectionCompression::Other(code) => {
                    return Err(GrannyError::new(format!("model dosyası desteklenmeyen bir sıkıştırma kullanıyor (tür {code})")));
                }
            }
        }

        // Resolve the pointers.
        let resolve = |section: usize, offset: usize| -> Option<usize> {
            let base = *section_bases.get(section)?;
            (offset <= raw_sections[section].info.expanded_size).then_some(base + offset)
        };
        let mut pointers = HashMap::new();
        for (index, section) in raw_sections.iter().enumerate() {
            if section.info.fixup_count == 0 {
                continue;
            }
            let fixup_table = fixup_table(bytes, section.info.compression, section.fixup_offset, section.info.fixup_count)?;
            for fixup in 0..section.info.fixup_count {
                let record = fixup * FIXUP_RECORD_SIZE;
                let (Some(source_offset), Some(target_section), Some(target_offset)) = (read_u32(&fixup_table, record), read_u32(&fixup_table, record + 4), read_u32(&fixup_table, record + 8)) else {
                    return Err(truncated());
                };
                // A fix-up that points outside the file's sections is ignored, like a null pointer.
                if let (Some(source), Some(target)) = (resolve(index, source_offset as usize), resolve(target_section as usize, target_offset as usize)) {
                    pointers.insert(source, target);
                }
            }
        }
        let root_type_address = resolve(root_type_section, root_type_offset).ok_or_else(|| GrannyError::new("model dosyasının kök tür başvurusu geçersiz"))?;
        let root_object_address = resolve(root_object_section, root_object_offset).ok_or_else(|| GrannyError::new("model dosyasının kök nesne başvurusu geçersiz"))?;
        Ok(Self { revision, type_tag, pointer_size, sections: raw_sections.iter().map(|section| section.info).collect(), image, pointers, root_type_address, root_object_address })
    }

    /// Size of a pointer inside the image (4 or 8 bytes).
    pub fn pointer_size(&self) -> usize {
        self.pointer_size
    }

    /// Size of the expanded image.
    pub fn image_size(&self) -> usize {
        self.image.len()
    }

    pub fn bytes(&self, address: usize, length: usize) -> Option<&[u8]> {
        self.image.get(address..address.checked_add(length)?)
    }

    pub fn read_u32(&self, address: usize) -> Option<u32> {
        read_u32(&self.image, address)
    }

    pub fn read_i32(&self, address: usize) -> Option<i32> {
        self.read_u32(address).map(|value| value as i32)
    }

    pub fn read_f32(&self, address: usize) -> Option<f32> {
        self.read_u32(address).map(f32::from_bits)
    }

    /// Where the pointer stored at `address` points (`None` for a null pointer).
    pub fn pointer(&self, address: usize) -> Option<usize> {
        self.pointers.get(&address).copied()
    }

    /// The NUL terminated string the pointer at `address` points to (latin1 decoded).
    pub fn string_at_pointer(&self, address: usize) -> Option<String> {
        let start = self.pointer(address)?;
        let tail = self.image.get(start..)?;
        let length = tail.iter().position(|byte| *byte == 0).unwrap_or(tail.len()).min(4096);
        Some(tail[..length].iter().map(|byte| char::from(*byte)).collect())
    }
}

/// Builds file bytes for tests: one uncompressed section holding `image`, with `fixups` as (source offset, target
/// offset) pairs, the root type at `root_type_offset` and the root object at `root_object_offset`.
pub fn encode_single_section_file(image: &[u8], fixups: &[(u32, u32)], root_type_offset: u32, root_object_offset: u32) -> Vec<u8> {
    const HEADER_SIZE: usize = 0x38;
    let section_table = MAGIC_BLOCK_SIZE + HEADER_SIZE;
    let data_offset = section_table + SECTION_RECORD_SIZE;
    let fixup_offset = data_offset + image.len();
    let mut bytes = MAGIC_REVISION_6.to_vec();
    bytes.resize(MAGIC_BLOCK_SIZE, 0);
    let header: [u32; 14] = [6, 0, 0, HEADER_SIZE as u32, 1, 0, root_type_offset, 0, root_object_offset, 0x8000_0010, 0, 0, 0, 0];
    for value in header {
        bytes.extend_from_slice(&value.to_le_bytes());
    }
    let section: [u32; 11] = [0, data_offset as u32, image.len() as u32, image.len() as u32, 4, image.len() as u32, image.len() as u32, fixup_offset as u32, fixups.len() as u32, 0, 0];
    for value in section {
        bytes.extend_from_slice(&value.to_le_bytes());
    }
    bytes.extend_from_slice(image);
    for (source, target) in fixups {
        for value in [*source, 0, *target] {
            bytes.extend_from_slice(&value.to_le_bytes());
        }
    }
    bytes
}

#[cfg(test)]
#[path = "../../../../../../tests/unit/shared/assets/formats/granny/container.rs"]
mod tests;
