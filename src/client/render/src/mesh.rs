//! Triangle meshes on the GPU.

use glam::Vec3;
use wgpu::util::DeviceExt;

use crate::visibility::BoundingBox;

/// One corner of a lit, textured triangle.
#[repr(C)]
#[derive(Debug, Clone, Copy, PartialEq, bytemuck::Pod, bytemuck::Zeroable)]
pub struct MeshVertex {
    pub position: [f32; 3],
    pub normal: [f32; 3],
    /// (U, V) with V = 0 at the top row of the texture, as Direct3D and the game's models use it.
    pub texture_coordinates: [f32; 2],
}

impl MeshVertex {
    const ATTRIBUTES: [wgpu::VertexAttribute; 3] = wgpu::vertex_attr_array![0 => Float32x3, 1 => Float32x3, 2 => Float32x2];

    pub(crate) fn buffer_layout() -> wgpu::VertexBufferLayout<'static> {
        wgpu::VertexBufferLayout { array_stride: size_of::<Self>() as wgpu::BufferAddress, step_mode: wgpu::VertexStepMode::Vertex, attributes: &Self::ATTRIBUTES }
    }
}

/// Vertices and triangle indices of one mesh. Parts of it (index ranges) can be drawn with different materials.
pub struct GpuMesh {
    pub(crate) vertex_buffer: wgpu::Buffer,
    pub(crate) index_buffer: wgpu::Buffer,
    index_count: u32,
    /// Around the vertices as they were given: a pass whose shader moves them has to allow for it.
    pub(crate) bounds: BoundingBox,
}

impl GpuMesh {
    pub fn new(device: &wgpu::Device, label: &str, vertices: &[MeshVertex], indices: &[u32]) -> Self {
        Self::from_vertices(device, label, vertices, indices, BoundingBox::around(vertices.iter().map(|vertex| Vec3::from(vertex.position))))
    }

    /// The buffers of a mesh in any vertex format; the mesh types of the other passes are built on it.
    pub(crate) fn from_vertices<Vertex: bytemuck::Pod>(device: &wgpu::Device, label: &str, vertices: &[Vertex], indices: &[u32], bounds: BoundingBox) -> Self {
        let vertex_buffer = device.create_buffer_init(&wgpu::util::BufferInitDescriptor { label: Some(label), contents: bytemuck::cast_slice(vertices), usage: wgpu::BufferUsages::VERTEX });
        let index_buffer = device.create_buffer_init(&wgpu::util::BufferInitDescriptor { label: Some(label), contents: bytemuck::cast_slice(indices), usage: wgpu::BufferUsages::INDEX });
        Self { vertex_buffer, index_buffer, index_count: indices.len() as u32, bounds }
    }

    pub fn index_count(&self) -> u32 {
        self.index_count
    }
}
