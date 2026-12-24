//! `.mde` effect meshes: the arrow of a bow, the ring of an explosion. A few sub meshes, each with its own picture
//! and with its triangles written out anew for every frame of its animation. Port of `CEffectMesh::OnLoad`
//! (`EffectLib/EffectMesh.cpp`); the files are the client's own format, not Granny files.
//!
//! ```text
//! "EffectData\0" | "MDEData002\0"    i32 sub mesh count    i32 frame count
//! per sub mesh:  char name[32]  char picture[128]
//!   EffectData:  u32 vertices, corners, texture vertices   (once, the same for every frame)
//!   per frame:   [MDEData002: u8 changed]  f32 visibility  [MDEData002: the three counts]
//!                f32 position[3] ...  i32 position index per corner ...
//!                f32 texture coordinates[2] ...  i32 texture index per corner ...
//! ```

use crate::formats::byte_reader::ByteReader;
use crate::formats::format_error::FormatError;

const FILE_KIND: &str = "mde";
/// The two versions of the format, by the text the file starts with (eleven bytes with the closing zero).
const FIRST_VERSION: &str = "EffectData";
const SECOND_VERSION: &str = "MDEData002";
const HEADER_SIZE: usize = 11;
const NAME_SIZE: usize = 32;
const PICTURE_SIZE: usize = 128;
/// Bytes of a position, of a pair of texture coordinates and of an index.
const POSITION_SIZE: usize = 12;
const TEXTURE_COORDINATES_SIZE: usize = 8;
const INDEX_SIZE: usize = 4;

/// One corner of a triangle.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct EffectMeshCorner {
    pub position: [f32; 3],
    /// V already turned over, as the client hands it to Direct3D (pictures repeat, so it may be negative).
    pub texture_coordinates: [f32; 2],
}

/// The triangles of a sub mesh at one frame of the animation.
#[derive(Debug, Clone, PartialEq)]
pub struct EffectMeshFrame {
    /// Opacity of the whole sub mesh in this frame.
    pub visibility: f32,
    /// Three corners per triangle.
    pub corners: Vec<EffectMeshCorner>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct EffectSubMesh {
    pub name: String,
    /// The picture as the file names it: a texture, or an `.ifl` list of the textures an animation goes through.
    pub picture_file: String,
    /// One per frame of the file.
    pub frames: Vec<EffectMeshFrame>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct EffectMeshFile {
    pub frame_count: usize,
    pub sub_meshes: Vec<EffectSubMesh>,
}

/// How many positions, triangle corners and texture coordinates a frame has.
#[derive(Clone, Copy)]
struct FrameCounts {
    positions: usize,
    corners: usize,
    texture_coordinates: usize,
}

impl FrameCounts {
    fn read(reader: &mut ByteReader<'_>) -> Result<Self, FormatError> {
        Ok(Self { positions: reader.unsigned_32()? as usize, corners: reader.unsigned_32()? as usize, texture_coordinates: reader.unsigned_32()? as usize })
    }
}

impl EffectMeshFile {
    pub fn parse(data: &[u8]) -> Result<Self, FormatError> {
        let mut reader = ByteReader::new(data, FILE_KIND);
        let header = reader.fixed_text(HEADER_SIZE)?;
        let is_second_version = match header.as_str() {
            FIRST_VERSION => false,
            SECOND_VERSION => true,
            _ => return Err(reader.error(format!("bilinmeyen başlık '{header}'"))),
        };
        let mut count = |name: &str| {
            let number = reader.signed_32()?;
            usize::try_from(number).map_err(|_| reader.error(format!("geçersiz {name} sayısı {number}")))
        };
        let (sub_mesh_count, frame_count) = (count("parça")?, count("kare")?);
        // Not reserved by the counts: a damaged file must end in an error, not in a huge allocation.
        let mut sub_meshes = Vec::new();
        for _ in 0..sub_mesh_count {
            let name = reader.fixed_text(NAME_SIZE)?;
            let picture_file = reader.fixed_text(PICTURE_SIZE)?;
            let shared_counts = if is_second_version { None } else { Some(FrameCounts::read(&mut reader)?) };
            let mut frames = Vec::new();
            for _ in 0..frame_count {
                if is_second_version {
                    // "This frame differs from the last one"; the client reads it and does nothing with it.
                    reader.byte()?;
                }
                let visibility = reader.real()?;
                let counts = match shared_counts {
                    Some(counts) => counts,
                    None => FrameCounts::read(&mut reader)?,
                };
                frames.push(EffectMeshFrame { visibility, corners: read_corners(&mut reader, counts)? });
            }
            sub_meshes.push(EffectSubMesh { name, picture_file, frames });
        }
        Ok(Self { frame_count, sub_meshes })
    }
}

/// `count` little endian groups of `N` numbers (`f32`), after making sure the file is long enough for them.
fn read_real_groups<const N: usize>(reader: &mut ByteReader<'_>, count: usize, group_size: usize) -> Result<Vec<[f32; N]>, FormatError> {
    if count.saturating_mul(group_size) > reader.remaining() {
        return Err(reader.error(format!("{count} öğe için veri yetmiyor")));
    }
    (0..count).map(|_| reader.reals::<N>()).collect()
}

fn read_indices(reader: &mut ByteReader<'_>, count: usize) -> Result<Vec<usize>, FormatError> {
    if count.saturating_mul(INDEX_SIZE) > reader.remaining() {
        return Err(reader.error(format!("{count} sıra numarası için veri yetmiyor")));
    }
    (0..count).map(|_| reader.unsigned_32().map(|index| index as usize)).collect()
}

fn read_corners(reader: &mut ByteReader<'_>, counts: FrameCounts) -> Result<Vec<EffectMeshCorner>, FormatError> {
    let positions = read_real_groups::<3>(reader, counts.positions, POSITION_SIZE)?;
    let position_indices = read_indices(reader, counts.corners)?;
    let texture_coordinates = read_real_groups::<2>(reader, counts.texture_coordinates, TEXTURE_COORDINATES_SIZE)?;
    let texture_indices = read_indices(reader, counts.corners)?;
    position_indices
        .into_iter()
        .zip(texture_indices)
        .map(|(position_index, texture_index)| match (positions.get(position_index), texture_coordinates.get(texture_index)) {
            (Some(&position), Some(&[u, v])) => Ok(EffectMeshCorner { position, texture_coordinates: [u, -v] }),
            _ => Err(reader.error(format!("köşe numarası sınır dışı ({position_index}, {texture_index})"))),
        })
        .collect()
}

#[cfg(test)]
#[path = "../../../../../../tests/unit/shared/assets/formats/effect/effect_mesh.rs"]
mod tests;
