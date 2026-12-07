//! Reading Granny (`.gr2`) model files in pure Rust, as far as showing a static textured mesh needs. The client
//! reads these files through `granny2.dll` (`EterGrnLib/Model.cpp`, `Mesh.cpp`, `Material.cpp`); the headers in
//! `Extern/include/granny2.*.h` name the structures.
//!
//! * [`oodle1`], [`bitknit`]: section decompression (Granny 2.4 - 2.9 exporters use Oodle1, 2.11+ BitKnit 2).
//! * [`container`]: file header, section table, pointer fix-ups: one flat memory image with resolved pointers.
//! * [`object_tree`]: typed access to the objects in that image through the type descriptions stored in the file.
//! * [`model`]: meshes (positions, normals, texture coordinates, triangles, bone bindings and per vertex bone
//!   indices / weights), materials' texture names and the skeleton (bone hierarchy, rest pose, inverse bind
//!   matrices).
//! * [`skinning`]: pure pose math: mesh bone bindings resolved against a skeleton, skinning matrix palettes, pose
//!   blending.
//! * [`animation`]: skeletal animations (track groups, transform tracks, every curve format found in the game's
//!   files) and pure sampling of a bone's local transform at a time.
//!
//! Supported: file format revisions 6 and 7, little endian, 32 and 64 bit pointers, uncompressed, Oodle1 and BitKnit
//! sections, animation. Not supported: big endian files, morph targets. (Oodle0 sections do not occur in the game.)

pub mod animation;
pub mod bitknit;
pub mod container;
pub mod model;
pub mod object_tree;
pub mod oodle1;
pub mod skinning;
#[cfg(test)]
#[path = "../../../../../../tests/unit/shared/assets/formats/granny/skinning_real_data_tests.rs"]
mod skinning_real_data_tests;

use std::fmt;

/// Why a file could not be read, as a sentence for the user.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GrannyError(pub String);

impl GrannyError {
    pub fn new(message: impl Into<String>) -> Self {
        Self(message.into())
    }
}

impl fmt::Display for GrannyError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(formatter, "{}", self.0)
    }
}

impl std::error::Error for GrannyError {}
