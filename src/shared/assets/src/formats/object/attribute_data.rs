//! `.mdatr`: the collision shapes and walkable height meshes of a building / dungeon block model. It sits beside the
//! model with the same name (`house.gr2` -> `house.mdatr`, `MapType.cpp`). Port of `CAttributeData::OnLoad`
//! (`EterLib/AttributeData.cpp`); shapes from `EterLib/CollisionData.h`.
//!
//! ```text
//! char[14]  "AttributeData\0"
//! u32       collision shape count
//! u32       height mesh count
//! per shape:  u32 type, char[32] name, f32[3] position, type dependent f32 dimensions, f32[4] rotation (x y z w)
//!             plane 2, box 3, sphere 1, cylinder 2, AABB 3, OBB 3 dimensions; other types none
//! per mesh:   char[32] name, u32 vertex count, vertex count * f32[3] (a triangle list in model space)
//! ```
//!
//! The height meshes are what characters stand on (bridges, floors, stairs); the shapes block movement.

use crate::formats::byte_reader::ByteReader;
use crate::formats::format_error::FormatError;

const FILE_KIND: &str = "mdatr";
const HEADER: &[u8; 14] = b"AttributeData\0";
/// Size of the name fields.
const NAME_SIZE: usize = 32;
/// The client widens the height radius by this much (`GetMaximizeRadius`).
const RADIUS_MARGIN: f32 = 50.0;

/// The shape of a collision volume and its sizes (`ECollisionType`, `fDimensions`).
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum CollisionShape {
    /// Two sizes, as stored (`fDimensions[0..2]`).
    Plane {
        size: [f32; 2],
    },
    /// Three sizes, as stored.
    Box {
        size: [f32; 3],
    },
    Sphere {
        radius: f32,
    },
    Cylinder {
        radius: f32,
        height: f32,
    },
    AxisAlignedBox {
        size: [f32; 3],
    },
    OrientedBox {
        size: [f32; 3],
    },
    /// A type number the client does not know; it reads no dimensions for it.
    Unknown {
        type_number: u32,
    },
}

impl CollisionShape {
    fn read(type_number: u32, reader: &mut ByteReader) -> Result<Self, FormatError> {
        Ok(match type_number {
            0 => Self::Plane { size: reader.reals::<2>()? },
            1 => Self::Box { size: reader.reals::<3>()? },
            2 => Self::Sphere { radius: reader.real()? },
            3 => {
                let [radius, height] = reader.reals::<2>()?;
                Self::Cylinder { radius, height }
            }
            4 => Self::AxisAlignedBox { size: reader.reals::<3>()? },
            5 => Self::OrientedBox { size: reader.reals::<3>()? },
            other => Self::Unknown { type_number: other },
        })
    }
}

/// A collision volume in model space (`CStaticCollisionData`).
#[derive(Debug, Clone, PartialEq)]
pub struct CollisionVolume {
    pub name: String,
    pub position: [f32; 3],
    pub shape: CollisionShape,
    /// Quaternion x, y, z, w.
    pub rotation: [f32; 4],
}

/// A walkable surface: a triangle list (three vertices per triangle) in model space (`THeightData`).
#[derive(Debug, Clone, PartialEq)]
pub struct HeightMesh {
    pub name: String,
    pub vertices: Vec<[f32; 3]>,
}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct AttributeData {
    pub collision_volumes: Vec<CollisionVolume>,
    pub height_meshes: Vec<HeightMesh>,
}

impl AttributeData {
    /// Reads a whole file. Bytes after the last mesh are ignored, as by the client.
    pub fn parse(data: &[u8]) -> Result<Self, FormatError> {
        // 17 files in the packs are only the 13 signature letters, without the terminating zero and the counts.
        // The client would read past them; here they mean "no collision, no height" (decision, see docs).
        if data == &HEADER[..HEADER.len() - 1] {
            return Ok(Self::default());
        }
        let mut reader = ByteReader::new(data, FILE_KIND);
        if reader.bytes(HEADER.len())? != HEADER {
            return Err(reader.error("'AttributeData' imzası yok"));
        }
        let collision_count = reader.unsigned_32()?;
        let height_count = reader.unsigned_32()?;
        // Counts are checked against the bytes left before anything is reserved: a broken count must not allocate.
        let minimum_collision_size = 4 + NAME_SIZE + 12 + 16;
        if collision_count as usize > reader.remaining() / minimum_collision_size {
            return Err(reader.error(format!("{collision_count} çarpışma şekli bu boyuta sığmaz")));
        }
        let collision_volumes = (0..collision_count)
            .map(|_| {
                let type_number = reader.unsigned_32()?;
                let name = reader.fixed_text(NAME_SIZE)?;
                let position = reader.reals::<3>()?;
                let shape = CollisionShape::read(type_number, &mut reader)?;
                let rotation = reader.reals::<4>()?;
                Ok(CollisionVolume { name, position, shape, rotation })
            })
            .collect::<Result<_, FormatError>>()?;
        let height_meshes = (0..height_count)
            .map(|_| {
                let name = reader.fixed_text(NAME_SIZE)?;
                let vertex_count = reader.unsigned_32()? as usize;
                if vertex_count > reader.remaining() / 12 {
                    return Err(reader.error(format!("{vertex_count} köşe bu boyuta sığmaz")));
                }
                let vertices = (0..vertex_count).map(|_| reader.reals::<3>()).collect::<Result<_, _>>()?;
                Ok(HeightMesh { name, vertices })
            })
            .collect::<Result<_, FormatError>>()?;
        Ok(Self { collision_volumes, height_meshes })
    }

    /// The radius the client uses to decide whether a character is near the height meshes: the largest absolute
    /// coordinate of any vertex plus 50 (`GetMaximizeRadius`); 0 without meshes.
    pub fn maximum_radius(&self) -> f32 {
        self.height_meshes.iter().flat_map(|mesh| &mesh.vertices).flat_map(|vertex| vertex.iter()).fold(0.0, |radius: f32, coordinate| radius.max(coordinate.abs() + RADIUS_MARGIN))
    }
}

#[cfg(test)]
#[path = "../../../../../../tests/unit/shared/assets/formats/object/attribute_data.rs"]
mod tests;
