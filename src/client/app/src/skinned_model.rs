//! Granny models uploaded for skeletal animation: the meshes with their per vertex bones on the GPU
//! ([`SkinnedModelGeometry`]) together with what posing them needs on the CPU (the skeletons and every mesh's bone
//! bindings). Like [`ModelGeometry`](crate::model_loading::ModelGeometry) it is shared through the
//! [`ResourceManager`](crate::resource_manager::ResourceManager): a hundred wolves are one copy of it, each with a
//! pose of its own ([`AnimatedModel`](crate::animated_model::AnimatedModel)).
//!
//! Rigid meshes (a monster's weapon, a sword that is a model of its own) are uploaded in the same vertex format,
//! every vertex following the mesh's one bone with full weight, so one pass draws a whole character.

use anyhow::{Result, bail};
use glam::Vec3;
use hyunasf_assets::formats::granny::model::{BoneBinding, ModelMesh, Skeleton, StaticModel};
use hyunasf_render::{GpuSkinnedMesh, SkinnedMeshVertex};

use crate::model_loading::GeometryPart;

/// The bones of a vertex whose mesh carries none: the first one, entirely.
const FIRST_BONE_ONLY: ([u8; 4], [f32; 4]) = ([0; 4], [1.0, 0.0, 0.0, 0.0]);

/// The mesh's vertex arrays woven into the renderer's skinned vertex format. Positions and normals stay in the bind
/// pose and bone indices stay positions in the mesh's own bone bindings: the pose arrives with every draw as one
/// matrix per binding.
pub fn skinned_mesh_vertices(mesh: &ModelMesh) -> Vec<SkinnedMeshVertex> {
    mesh.positions
        .iter()
        .enumerate()
        .map(|(index, position)| SkinnedMeshVertex {
            position: *position,
            normal: mesh.normals.get(index).copied().unwrap_or([0.0, 0.0, 1.0]),
            texture_coordinates: mesh.texture_coordinates.get(index).copied().unwrap_or([0.0, 0.0]),
            bone_indices: mesh.bone_indices.get(index).copied().unwrap_or(FIRST_BONE_ONLY.0),
            bone_weights: mesh.bone_weights.get(index).copied().unwrap_or(FIRST_BONE_ONLY.1),
        })
        .collect()
}

pub struct SkinnedGeometryMesh {
    pub name: String,
    pub mesh: GpuSkinnedMesh,
    pub parts: Vec<GeometryPart>,
    /// The bones the mesh's vertices name, in the order their indices mean. A draw needs one matrix per entry.
    pub bone_bindings: Vec<BoneBinding>,
    /// The mesh is deformed by several bones; otherwise it moves as a whole with its one bone.
    pub skinned: bool,
    /// Position in [`SkinnedModelGeometry::skeletons`] of the skeleton the mesh was bound to in its file.
    pub skeleton_index: Option<usize>,
}

/// The meshes of one model file on the GPU plus its skeletons; shared by every use of the model.
pub struct SkinnedModelGeometry {
    pub pack_path: String,
    pub meshes: Vec<SkinnedGeometryMesh>,
    pub skeletons: Vec<Skeleton>,
    /// Smallest box around every vertex in the bind pose, in model space.
    pub bounds: (Vec3, Vec3),
    pub vertex_count: usize,
    pub triangle_count: usize,
}

impl SkinnedModelGeometry {
    /// Uploads the meshes of `model`, which was read from `pack_path`.
    pub fn upload(device: &wgpu::Device, pack_path: &str, model: &StaticModel) -> Result<Self> {
        let Some((minimum, maximum)) = model.bounds() else { bail!("'{pack_path}' içinde çizilebilir mesh yok (yalnızca animasyon ya da desteklenmeyen sıkıştırma olabilir)") };
        let meshes = model
            .meshes
            .iter()
            .map(|mesh| SkinnedGeometryMesh {
                name: mesh.name.clone(),
                mesh: GpuSkinnedMesh::new(device, &mesh.name, &skinned_mesh_vertices(mesh), &mesh.indices),
                parts: GeometryPart::all_of_mesh(pack_path, mesh),
                bone_bindings: mesh.bone_bindings.clone(),
                skinned: mesh.skinned,
                skeleton_index: mesh.skeleton_index,
            })
            .collect();
        Ok(Self {
            pack_path: pack_path.to_string(),
            meshes,
            skeletons: model.skeletons.clone(),
            bounds: (Vec3::from(minimum), Vec3::from(maximum)),
            vertex_count: model.vertex_count(),
            triangle_count: model.triangle_count(),
        })
    }

    /// Position in [`skeletons`](Self::skeletons) of the skeleton the model is posed with: the one its first bound
    /// mesh uses (files with a second skeleton are rare: 6 of the 4 800 character, monster and NPC models). `None`
    /// for a file without any skeleton.
    pub fn main_skeleton_index(&self) -> Option<usize> {
        self.meshes.iter().find_map(|mesh| mesh.skeleton_index).filter(|index| *index < self.skeletons.len()).or(if self.skeletons.is_empty() { None } else { Some(0) })
    }

    pub fn main_skeleton(&self) -> Option<&Skeleton> {
        self.main_skeleton_index().map(|index| &self.skeletons[index])
    }

    /// GPU memory of the vertex and index buffers.
    pub fn memory_bytes(&self) -> u64 {
        (self.vertex_count * size_of::<SkinnedMeshVertex>() + self.triangle_count * 3 * size_of::<u32>()) as u64
    }

    pub fn skinned_mesh_count(&self) -> usize {
        self.meshes.iter().filter(|mesh| mesh.skinned).count()
    }
}

#[cfg(test)]
#[path = "../../../../tests/unit/client/app/skinned_model.rs"]
mod tests;
