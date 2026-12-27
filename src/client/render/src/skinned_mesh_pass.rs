//! The pass that draws lit, textured meshes deformed by a skeleton. It is the mesh pass with one more input: every
//! draw brings the matrices of its bones, and the vertex shader blends them (`shaders/skinned_mesh.wgsl`, which
//! builds on `mesh.wgsl`). The old client deforms on the CPU into a dynamic vertex buffer
//! (`CGrannyModelInstance::DeformPNTVertices`); here the mesh stays untouched on the GPU and is shared by every
//! character that wears it.
//!
//! The bone matrices of all draws of a frame live in one storage buffer, the *bone palette*; a draw's object
//! uniform says where its matrices start. Draws that pass the same slice of matrices (the material parts of one
//! mesh) share one copy.
//!
//! The palette's bind group also carries the two *sphere maps* polished equipment mirrors (armor, weapons): they
//! are the same for every draw, and a fourth group is all a pipeline may have.

use std::collections::HashMap;
use std::ops::Range;

use glam::Mat4;

use crate::draw_list::{SkinnedMeshDraw, casts_shadow, is_solid};
use crate::gpu_context::GpuContext;
use crate::mesh_pass::{LitMeshPipelineDescription, LitMeshPipelines, MeshStage, ObjectUniform, SHADOW_CULL_MODE};
use crate::shadow_maps::DepthPipelineDescription;
use crate::shared_bindings::{DrawUniformPool, SharedBindings, world_shader_source};
use crate::skinned_mesh::SkinnedMeshVertex;
use crate::texture::GpuTexture;

/// Characters are drawn from both sides (`CActorInstance::OnRender` sets `D3DCULL_NONE`): capes, skirts and hair
/// are single sheets.
const CHARACTER_CULL_MODE: Option<wgpu::Face> = None;

/// A bone matrix as the shader reads it: column major, applied to column vectors.
pub type BoneMatrix = [[f32; 4]; 4];

/// Where the bone matrices of each draw are in the frame's palette, and the palette itself.
#[derive(Debug, Default, PartialEq)]
pub(crate) struct BonePaletteLayout {
    pub(crate) matrices: Vec<BoneMatrix>,
    /// For every draw, in draw order: (first matrix, matrix count).
    pub(crate) ranges: Vec<(u32, u32)>,
}

impl BonePaletteLayout {
    /// The range of a draw without bone matrices: one identity matrix every palette starts with, so such a mesh is
    /// drawn in its bind pose.
    const UNPOSED_RANGE: (u32, u32) = (0, 1);

    /// Lays the draws' bone matrices out one after another. Draws that borrow the very same slice share its copy.
    pub(crate) fn from_palettes<'palette>(palettes: impl Iterator<Item = &'palette [BoneMatrix]>) -> Self {
        let mut layout = Self { matrices: vec![Mat4::IDENTITY.to_cols_array_2d()], ranges: Vec::new() };
        let mut range_by_slice: HashMap<(*const BoneMatrix, usize), (u32, u32)> = HashMap::new();
        for palette in palettes {
            let range = if palette.is_empty() {
                Self::UNPOSED_RANGE
            } else {
                *range_by_slice.entry((palette.as_ptr(), palette.len())).or_insert_with(|| {
                    let first_matrix = layout.matrices.len() as u32;
                    layout.matrices.extend_from_slice(palette);
                    (first_matrix, palette.len() as u32)
                })
            };
            layout.ranges.push(range);
        }
        layout
    }
}

/// How many sphere maps there are: one for armor, one for weapons (`CGrannyMaterial::CreateSphereMap` 0 and 1).
pub const SPHERE_MAP_COUNT: usize = 2;

/// The frame's bone matrices on the GPU (the buffer grows when a frame has more than before), bound together with
/// the sphere maps.
struct BonePaletteBuffer {
    layout: wgpu::BindGroupLayout,
    buffer: wgpu::Buffer,
    bind_group: wgpu::BindGroup,
    sphere_map_views: [wgpu::TextureView; SPHERE_MAP_COUNT],
    sphere_map_sampler: wgpu::Sampler,
    /// Matrices the buffer has room for.
    capacity: u64,
}

impl BonePaletteBuffer {
    /// Room for a few dozen characters before the first growth.
    const INITIAL_CAPACITY: u64 = 4096;
    const LABEL: &'static str = "bone palette";

    /// `no_sphere_map` stands in for both sphere maps until the game sets its own: black, so nothing is mirrored
    /// (what the old client's shader reads from an empty texture stage).
    fn new(device: &wgpu::Device, shared: &SharedBindings, no_sphere_map: &GpuTexture) -> Self {
        let sphere_map_entry = |binding: u32| wgpu::BindGroupLayoutEntry { binding, visibility: wgpu::ShaderStages::FRAGMENT, ty: wgpu::BindingType::Texture { sample_type: wgpu::TextureSampleType::Float { filterable: true }, view_dimension: wgpu::TextureViewDimension::D2, multisampled: false }, count: None };
        let layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("bone palette layout"),
            entries: &[
                wgpu::BindGroupLayoutEntry { binding: 0, visibility: wgpu::ShaderStages::VERTEX, ty: wgpu::BindingType::Buffer { ty: wgpu::BufferBindingType::Storage { read_only: true }, has_dynamic_offset: false, min_binding_size: None }, count: None },
                sphere_map_entry(1),
                sphere_map_entry(2),
                wgpu::BindGroupLayoutEntry { binding: 3, visibility: wgpu::ShaderStages::FRAGMENT, ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering), count: None },
            ],
        });
        let buffer = Self::create_buffer(device, Self::INITIAL_CAPACITY);
        let sphere_map_views = [no_sphere_map.view.clone(), no_sphere_map.view.clone()];
        // Sphere maps repeat: their coordinates slide with time.
        let sphere_map_sampler = shared.repeating_sampler.clone();
        let bind_group = Self::create_bind_group(device, &layout, &buffer, &sphere_map_views, &sphere_map_sampler);
        Self { layout, buffer, bind_group, sphere_map_views, sphere_map_sampler, capacity: Self::INITIAL_CAPACITY }
    }

    fn create_buffer(device: &wgpu::Device, capacity: u64) -> wgpu::Buffer {
        device.create_buffer(&wgpu::BufferDescriptor { label: Some(Self::LABEL), size: capacity * size_of::<BoneMatrix>() as u64, usage: wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_DST, mapped_at_creation: false })
    }

    fn create_bind_group(device: &wgpu::Device, layout: &wgpu::BindGroupLayout, buffer: &wgpu::Buffer, sphere_map_views: &[wgpu::TextureView; SPHERE_MAP_COUNT], sphere_map_sampler: &wgpu::Sampler) -> wgpu::BindGroup {
        device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some(Self::LABEL),
            layout,
            entries: &[
                wgpu::BindGroupEntry { binding: 0, resource: buffer.as_entire_binding() },
                wgpu::BindGroupEntry { binding: 1, resource: wgpu::BindingResource::TextureView(&sphere_map_views[0]) },
                wgpu::BindGroupEntry { binding: 2, resource: wgpu::BindingResource::TextureView(&sphere_map_views[1]) },
                wgpu::BindGroupEntry { binding: 3, resource: wgpu::BindingResource::Sampler(sphere_map_sampler) },
            ],
        })
    }

    fn rebind(&mut self, device: &wgpu::Device) {
        self.bind_group = Self::create_bind_group(device, &self.layout, &self.buffer, &self.sphere_map_views, &self.sphere_map_sampler);
    }

    fn set_sphere_maps(&mut self, device: &wgpu::Device, sphere_maps: [&GpuTexture; SPHERE_MAP_COUNT]) {
        self.sphere_map_views = sphere_maps.map(|sphere_map| sphere_map.view.clone());
        self.rebind(device);
    }

    fn upload(&mut self, context: &GpuContext, matrices: &[BoneMatrix]) {
        if matrices.len() as u64 > self.capacity {
            self.capacity = (matrices.len() as u64).next_power_of_two();
            self.buffer = Self::create_buffer(&context.device, self.capacity);
            self.rebind(&context.device);
        }
        context.queue.write_buffer(&self.buffer, 0, bytemuck::cast_slice(matrices));
    }
}

pub(crate) struct SkinnedMeshPass {
    pipelines: LitMeshPipelines,
    /// Draws the posed meshes into a shadow map.
    shadow_pipeline: wgpu::RenderPipeline,
    object_uniforms: DrawUniformPool<ObjectUniform>,
    bone_palette: BonePaletteBuffer,
}

impl SkinnedMeshPass {
    /// Bind group of the bone palette: after the three every world pipeline has.
    const BONE_PALETTE_GROUP: u32 = 3;
    /// Bind group of the bone palette in the shadow pipeline, which has no material group before it.
    const SHADOW_BONE_PALETTE_GROUP: u32 = 2;

    pub(crate) fn new(context: &GpuContext, shared: &SharedBindings) -> Self {
        let device = &context.device;
        let no_sphere_map = GpuTexture::solid_color(device, &context.queue, "no sphere map", [0, 0, 0, 255]);
        let bone_palette = BonePaletteBuffer::new(device, shared, &no_sphere_map);
        let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor { label: Some("skinned mesh shader"), source: world_shader_source!("shaders/mesh.wgsl", "shaders/skinned_mesh.wgsl") });
        let pipeline_layout = shared.pipeline_layout(device, "skinned mesh pipeline layout", &[&bone_palette.layout]);
        let pipelines = LitMeshPipelines::new(context, &LitMeshPipelineDescription { label: "skinned mesh pipeline", layout: &pipeline_layout, shader: &shader, vertex_entry_point: "skinned_vertex_main", vertex_buffer_layout: SkinnedMeshVertex::buffer_layout(), fragment_entry_point: "character_fragment_main", cull_mode: CHARACTER_CULL_MODE });
        let shadow_pipeline = shared.shadow_maps.create_depth_pipeline(
            device,
            DepthPipelineDescription {
                label: "skinned mesh shadow pipeline",
                shader_source: concat!(include_str!("shaders/shadow_mesh.wgsl"), include_str!("shaders/shadow_skinned_mesh.wgsl")),
                vertex_entry_point: "skinned_vertex_main",
                vertex_buffer_layouts: &[SkinnedMeshVertex::buffer_layout()],
                fragment_entry_point: None,
                geometry_layouts: &[DrawUniformPool::<ObjectUniform>::layout(shared), &bone_palette.layout],
                cull_mode: SHADOW_CULL_MODE,
            },
        );
        Self { pipelines, shadow_pipeline, object_uniforms: DrawUniformPool::new(context, shared, "skinned mesh object uniforms"), bone_palette }
    }

    /// Replaces what polished armor (first) and polished weapons (second) mirror.
    pub(crate) fn set_sphere_maps(&mut self, context: &GpuContext, sphere_maps: [&GpuTexture; SPHERE_MAP_COUNT]) {
        self.bone_palette.set_sphere_maps(&context.device, sphere_maps);
    }

    /// Uploads the draws' uniforms and bone matrices before the render pass begins.
    pub(crate) fn prepare(&mut self, context: &GpuContext, shared: &SharedBindings, draws: &[SkinnedMeshDraw<'_>]) {
        if draws.is_empty() {
            return;
        }
        let palette = BonePaletteLayout::from_palettes(draws.iter().map(|draw| draw.bone_matrices));
        let uniforms: Vec<ObjectUniform> = draws
            .iter()
            .zip(&palette.ranges)
            .map(|(draw, range)| {
                let uniform = ObjectUniform::new(draw.model_matrix, draw.tint, draw.material.alpha_mode, *range).with_sun_glint(draw.catches_sun_glint);
                draw.shine.map_or(uniform, |shine| uniform.with_shine(shine.power, shine.sphere_map_index.min(SPHERE_MAP_COUNT - 1)))
            })
            .collect();
        self.object_uniforms.upload(context, shared, &uniforms);
        self.bone_palette.upload(context, &palette.matrices);
    }

    /// Issues the solid ones of the draws [`prepare`](Self::prepare) was called with, in the same order.
    pub(crate) fn draw(&self, render_pass: &mut wgpu::RenderPass<'_>, shared: &SharedBindings, draws: &[SkinnedMeshDraw<'_>]) {
        self.draw_stage(render_pass, shared, MeshStage::Solid, draws.iter().enumerate().filter(|(_, draw)| is_solid(&draw.tint)));
    }

    /// Draws one step of the fading body made of the draws in `body`, out of those [`prepare`](Self::prepare) was called with.
    pub(crate) fn draw_fading(&self, render_pass: &mut wgpu::RenderPass<'_>, shared: &SharedBindings, stage: MeshStage, draws: &[SkinnedMeshDraw<'_>], body: Range<usize>) {
        self.draw_stage(render_pass, shared, stage, body.clone().zip(&draws[body]));
    }

    /// `draws`: the draws with their numbers among all the frame's.
    fn draw_stage<'draw, 'resources: 'draw>(&self, render_pass: &mut wgpu::RenderPass<'_>, shared: &SharedBindings, stage: MeshStage, draws: impl Iterator<Item = (usize, &'draw SkinnedMeshDraw<'resources>)>) {
        let mut draws = draws.peekable();
        if draws.peek().is_none() {
            return;
        }
        render_pass.set_pipeline(self.pipelines.of_stage(stage));
        render_pass.set_bind_group(0, &shared.frame_bind_group, &[]);
        render_pass.set_bind_group(Self::BONE_PALETTE_GROUP, &self.bone_palette.bind_group, &[]);
        for (index, draw) in draws {
            let index_range = draw.index_range.start.min(draw.mesh.index_count())..draw.index_range.end.min(draw.mesh.index_count());
            if index_range.is_empty() {
                continue;
            }
            self.object_uniforms.bind(render_pass, index);
            render_pass.set_bind_group(2, &draw.material.bind_group, &[]);
            render_pass.set_vertex_buffer(0, draw.mesh.buffers.vertex_buffer.slice(..));
            render_pass.set_index_buffer(draw.mesh.buffers.index_buffer.slice(..), wgpu::IndexFormat::Uint32);
            render_pass.draw_indexed(index_range, 0, 0..1);
        }
    }
}

impl SkinnedMeshPass {
    /// Draws the posed meshes [`prepare`](Self::prepare) was called with into a shadow map, as seen from the
    /// light in `light_bind_group`.
    pub(crate) fn draw_shadow(&self, render_pass: &mut wgpu::RenderPass<'_>, light_bind_group: &wgpu::BindGroup, draws: &[SkinnedMeshDraw<'_>]) {
        if draws.is_empty() {
            return;
        }
        render_pass.set_pipeline(&self.shadow_pipeline);
        render_pass.set_bind_group(0, light_bind_group, &[]);
        render_pass.set_bind_group(Self::SHADOW_BONE_PALETTE_GROUP, &self.bone_palette.bind_group, &[]);
        for (index, draw) in draws.iter().enumerate() {
            let index_range = draw.index_range.start.min(draw.mesh.index_count())..draw.index_range.end.min(draw.mesh.index_count());
            if index_range.is_empty() || !casts_shadow(&draw.tint) {
                continue;
            }
            self.object_uniforms.bind(render_pass, index);
            render_pass.set_vertex_buffer(0, draw.mesh.buffers.vertex_buffer.slice(..));
            render_pass.set_index_buffer(draw.mesh.buffers.index_buffer.slice(..), wgpu::IndexFormat::Uint32);
            render_pass.draw_indexed(index_range, 0, 0..1);
        }
    }
}

#[cfg(test)]
#[path = "../../../../tests/unit/client/render/skinned_mesh_pass.rs"]
mod tests;
