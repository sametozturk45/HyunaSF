//! Triangle meshes on the GPU whose vertices follow the bones of a skeleton.

use glam::Vec3;

use crate::mesh::GpuMesh;
use crate::visibility::BoundingBox;

/// Bones that can move one vertex.
pub const BONES_PER_VERTEX: usize = 4;

/// One corner of a lit, textured triangle that is moved by up to four bones. Position and normal are in the mesh's
/// bind pose; the draw's bone matrices take them to the posed model.
#[repr(C)]
#[derive(Debug, Clone, Copy, PartialEq, bytemuck::Pod, bytemuck::Zeroable)]
pub struct SkinnedMeshVertex {
    pub position: [f32; 3],
    pub normal: [f32; 3],
    /// (U, V) with V = 0 at the top row of the texture, as Direct3D and the game's models use it.
    pub texture_coordinates: [f32; 2],
    /// Positions of the vertex's bones in the bone matrices of the draw
    /// ([`SkinnedMeshDraw::bone_matrices`](crate::draw_list::SkinnedMeshDraw::bone_matrices)).
    pub bone_indices: [u8; BONES_PER_VERTEX],
    /// How much each of those bones moves the vertex; they add up to one. A vertex of a rigid part has one bone with
    /// weight one.
    pub bone_weights: [f32; BONES_PER_VERTEX],
}

impl SkinnedMeshVertex {
    const ATTRIBUTES: [wgpu::VertexAttribute; 5] = wgpu::vertex_attr_array![0 => Float32x3, 1 => Float32x3, 2 => Float32x2, 3 => Uint8x4, 4 => Float32x4];

    pub(crate) fn buffer_layout() -> wgpu::VertexBufferLayout<'static> {
        wgpu::VertexBufferLayout { array_stride: size_of::<Self>() as wgpu::BufferAddress, step_mode: wgpu::VertexStepMode::Vertex, attributes: &Self::ATTRIBUTES }
    }
}

/// Vertices and triangle indices of one skinned mesh. Parts of it (index ranges) can be drawn with different
/// materials; the pose comes with every draw, so any number of characters share one mesh.
pub struct GpuSkinnedMesh {
    /// The same pair of buffers a rigid mesh has, holding [`SkinnedMeshVertex`] vertices.
    pub(crate) buffers: GpuMesh,
}

impl GpuSkinnedMesh {
    pub fn new(device: &wgpu::Device, label: &str, vertices: &[SkinnedMeshVertex], indices: &[u32]) -> Self {
        Self { buffers: GpuMesh::from_vertices(device, label, vertices, indices, BoundingBox::around(vertices.iter().map(|vertex| Vec3::from(vertex.position)))) }
    }

    pub fn index_count(&self) -> u32 {
        self.buffers.index_count()
    }
}

#[cfg(test)]
#[path = "../../../../tests/unit/client/render/skinned_mesh.rs"]
mod tests;
