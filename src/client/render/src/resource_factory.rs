//! Makes what stands in the world (materials, ground patches) for the renderer to draw. It is a part of its own
//! because the renderer is busy with a frame most of the time: a clone of the factory can go to another thread and
//! prepare what will be drawn later.

use crate::draw_list::AlphaMode;
use crate::gpu_context::GpuHandle;
use crate::renderer::MeshMaterial;
use crate::terrain::{GpuTerrainPatch, TerrainPatchDescription, TerrainPatchFactory};
use crate::texture::{GpuTexture, TextureError};

/// Clones make resources for the same renderer. A [`Renderer`](crate::renderer::Renderer) stands in for its factory
/// wherever one is asked for.
#[derive(Clone)]
pub struct WorldResourceFactory {
    pub(crate) material_layout: wgpu::BindGroupLayout,
    pub(crate) repeating_sampler: wgpu::Sampler,
    pub(crate) terrain_patches: TerrainPatchFactory,
}

impl WorldResourceFactory {
    /// Makes `texture` usable by mesh, terrain and water draws.
    pub fn create_material(&self, gpu: &GpuHandle, texture: &GpuTexture, alpha_mode: AlphaMode) -> MeshMaterial {
        let bind_group = gpu.device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("material"),
            layout: &self.material_layout,
            entries: &[wgpu::BindGroupEntry { binding: 0, resource: wgpu::BindingResource::TextureView(&texture.view) }, wgpu::BindGroupEntry { binding: 1, resource: wgpu::BindingResource::Sampler(&self.repeating_sampler) }],
        });
        MeshMaterial { bind_group, alpha_mode }
    }

    /// Uploads a terrain patch.
    pub fn create_terrain_patch(&self, gpu: &GpuHandle, description: &TerrainPatchDescription<'_>) -> Result<GpuTerrainPatch, TextureError> {
        self.terrain_patches.create_patch(gpu, description)
    }
}
