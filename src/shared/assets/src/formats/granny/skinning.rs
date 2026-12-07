//! From a skeleton's pose to the matrices that move a mesh's vertices: pure functions, no GPU types. The client
//! leaves this to `granny2.dll` (`GrannySampleModelAnimationsAccelerated`, `GrannyBuildWorldPose`,
//! `GrannyNewMeshBinding`, `GrannyDeformVertices`; called from `EterGrnLib/ModelInstanceUpdate.cpp` and `Mesh.cpp`).
//!
//! The steps, each one function:
//!
//! 1. Local transforms, one per bone: [`Animation::sample_skeleton`](super::animation::Animation::sample_skeleton),
//!    the rest pose, or a mix of two such sets ([`blended_local_transforms`]).
//! 2. World transforms: [`Skeleton::world_transforms`] (an animated model: the root track places it),
//!    [`Skeleton::world_transforms_from`] (a model attached to a bone of another one) or
//!    [`Skeleton::bind_world_transforms`] (no animation).
//! 3. Skinning transforms, one per bone: [`Skeleton::skinning_transforms`] (world times inverse bind world).
//! 4. Per mesh: a vertex names its bones by position in the mesh's bone bindings, and a binding names its bone by
//!    name. [`BoneBindingMap`] resolves the names against a skeleton once (also against the skeleton of *another*
//!    model: hair is bound to the body it is worn on); [`BoneBindingMap::palette`] then picks the mesh's matrices
//!    out of the skeleton's, in binding order, ready for a shader.
//!
//! [`skinned_position`] and [`skinned_bounds`] do on the CPU what the shader does, for tests and for sizing.

use super::animation::blend_quaternions;
use super::model::{AffineTransform, BoneBinding, BoneTransform, MAXIMUM_BONE_INFLUENCES, ModelMesh, Skeleton};

/// A 4 x 4 matrix applied to column vectors, column after column (`glam::Mat4::to_cols_array_2d`, WGSL
/// `mat4x4<f32>`).
pub type ColumnMajorMatrix = [[f32; 4]; 4];

/// Which bone of a skeleton each bone binding of a mesh means.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct BoneBindingMap {
    /// For every binding of the mesh: position of its bone in the skeleton's bones.
    pub skeleton_bone_indices: Vec<usize>,
    /// Names of the bindings the skeleton has no bone for. They follow [`BoneBindingMap::FALLBACK_BONE_INDEX`].
    pub unresolved_bone_names: Vec<String>,
}

impl BoneBindingMap {
    /// The bone a binding without a namesake follows: the skeleton's first bone, its root.
    pub const FALLBACK_BONE_INDEX: usize = 0;

    /// Resolves the bone names of `bindings` in `skeleton` (ASCII case insensitive, as `GrannyFindBoneByName`).
    pub fn resolve(bindings: &[BoneBinding], skeleton: &Skeleton) -> Self {
        let mut map = Self::default();
        for binding in bindings {
            match skeleton.bone_index(&binding.bone_name) {
                Some(index) => map.skeleton_bone_indices.push(index),
                None => {
                    map.skeleton_bone_indices.push(Self::FALLBACK_BONE_INDEX);
                    map.unresolved_bone_names.push(binding.bone_name.clone());
                }
            }
        }
        map
    }

    /// The mesh's skinning matrices in binding order, out of the skeleton's (`skinning_transforms`, one per bone).
    /// There is always at least one matrix: a mesh without bindings follows the fallback bone, and a bone the
    /// transforms do not cover leaves its vertices unmoved.
    pub fn palette(&self, skinning_transforms: &[AffineTransform]) -> Vec<ColumnMajorMatrix> {
        let mut palette = Vec::with_capacity(self.skeleton_bone_indices.len().max(1));
        self.write_palette(skinning_transforms, &mut palette);
        palette
    }

    /// [`palette`](Self::palette) into an existing vector (cleared first), so a model can reuse its storage every
    /// frame.
    pub fn write_palette(&self, skinning_transforms: &[AffineTransform], palette: &mut Vec<ColumnMajorMatrix>) {
        let matrix = |bone_index: usize| skinning_transforms.get(bone_index).unwrap_or(&AffineTransform::IDENTITY).to_column_major_matrix();
        palette.clear();
        palette.extend(self.skeleton_bone_indices.iter().map(|bone_index| matrix(*bone_index)));
        if palette.is_empty() {
            palette.push(matrix(Self::FALLBACK_BONE_INDEX));
        }
    }

    /// As [`palette`](Self::palette), but as transforms (for [`skinned_position`]).
    pub fn mesh_transforms(&self, skinning_transforms: &[AffineTransform]) -> Vec<AffineTransform> {
        let transform = |bone_index: usize| skinning_transforms.get(bone_index).copied().unwrap_or(AffineTransform::IDENTITY);
        if self.skeleton_bone_indices.is_empty() { vec![transform(Self::FALLBACK_BONE_INDEX)] } else { self.skeleton_bone_indices.iter().map(|bone_index| transform(*bone_index)).collect() }
    }
}

/// A pose between two poses of the same skeleton: `fraction` 0 gives `start`, 1 gives `end`. Positions and scale /
/// shear are mixed linearly, orientations along the short arc. This is the building block for cross fading from one
/// animation into the next (the client: `GrannyEaseControlIn` / `Out` in `ModelInstanceMotion.cpp`). Bones only one
/// of the poses has keep that pose's transform.
pub fn blended_local_transforms(start: &[BoneTransform], end: &[BoneTransform], fraction: f32) -> Vec<BoneTransform> {
    let fraction = if fraction.is_finite() { fraction.clamp(0.0, 1.0) } else { 0.0 };
    let mix = |from: f32, to: f32| from + (to - from) * fraction;
    (0..start.len().max(end.len()))
        .map(|index| match (start.get(index), end.get(index)) {
            (Some(from), Some(to)) => BoneTransform {
                position: std::array::from_fn(|axis| mix(from.position[axis], to.position[axis])),
                orientation: blend_quaternions(&from.orientation, &to.orientation, fraction),
                scale_shear: std::array::from_fn(|row| std::array::from_fn(|column| mix(from.scale_shear[row][column], to.scale_shear[row][column]))),
            },
            (Some(only), None) | (None, Some(only)) => *only,
            (None, None) => BoneTransform::IDENTITY,
        })
        .collect()
}

/// Where a bind pose vertex is in a pose: the weighted sum of what each of its bones makes of it
/// (`GrannyDeformVertices`). `mesh_transforms` are the mesh's skinning transforms in binding order
/// ([`BoneBindingMap::mesh_transforms`]); a bone outside them does not move the vertex.
pub fn skinned_position(position: [f32; 3], bone_indices: [u8; MAXIMUM_BONE_INFLUENCES], bone_weights: [f32; MAXIMUM_BONE_INFLUENCES], mesh_transforms: &[AffineTransform]) -> [f32; 3] {
    let mut skinned = [0.0f32; 3];
    for (bone_index, weight) in bone_indices.iter().zip(bone_weights) {
        if weight == 0.0 {
            continue;
        }
        let moved = mesh_transforms.get(usize::from(*bone_index)).map_or(position, |transform| transform.apply_to_point(position));
        for axis in 0..3 {
            skinned[axis] += moved[axis] * weight;
        }
    }
    skinned
}

/// The smallest box around every vertex of `mesh` in a pose: (minimum corner, maximum corner). `None` for a mesh
/// without (finite) vertices.
pub fn skinned_bounds(mesh: &ModelMesh, mesh_transforms: &[AffineTransform]) -> Option<([f32; 3], [f32; 3])> {
    const UNSKINNED: ([u8; MAXIMUM_BONE_INFLUENCES], [f32; MAXIMUM_BONE_INFLUENCES]) = ([0; MAXIMUM_BONE_INFLUENCES], [1.0, 0.0, 0.0, 0.0]);
    let mut points = mesh.positions.iter().enumerate().map(|(index, position)| skinned_position(*position, mesh.bone_indices.get(index).copied().unwrap_or(UNSKINNED.0), mesh.bone_weights.get(index).copied().unwrap_or(UNSKINNED.1), mesh_transforms)).filter(|point| point.iter().all(|value| value.is_finite()));
    let first = points.next()?;
    Some(points.fold((first, first), |(minimum, maximum), point| (std::array::from_fn(|axis| minimum[axis].min(point[axis])), std::array::from_fn(|axis| maximum[axis].max(point[axis])))))
}

#[cfg(test)]
#[path = "../../../../../../tests/unit/shared/assets/formats/granny/skinning.rs"]
mod tests;
