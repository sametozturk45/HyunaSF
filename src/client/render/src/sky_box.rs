//! The sky box: six pictures on the inside of a box that moves with the eye, drawn behind the world.
//!
//! The box is never built as geometry. Because the eye is always at its center, the direction a pixel looks in
//! decides which face it sees and where; the pass draws one triangle over the whole target and works that out per
//! pixel (`shaders/sky.wgsl`). Only the proportions of the box matter, never its size.

use glam::Vec3;
use wgpu::util::DeviceExt;

use crate::gpu_context::GpuContext;
use crate::shared_bindings::{SharedBindings, depth_state, world_shader_source};
use crate::texture::GpuTexture;

/// Faces of a sky box, in the order every face array uses: front (the wall at -Y of the world), back (+Y),
/// left (+X), right (-X), top (+Z), bottom (-Z). The names are the old client's (`CSkyBox::Refresh`).
pub const SKY_BOX_FACE_COUNT: usize = 6;

/// What a sky box is made of.
pub struct SkyBoxDescription<'textures> {
    /// Half the size of the box along the world's X, Y and Z axes; every component must be positive. A box that is
    /// not a cube stretches its pictures, as in the old client.
    pub half_extents: Vec3,
    /// The picture of each face ([`SKY_BOX_FACE_COUNT`] names the order); texture coordinate V runs down the side
    /// faces. `None` leaves the face undrawn: the frame's clear color shows there.
    pub faces: [Option<&'textures GpuTexture>; SKY_BOX_FACE_COUNT],
}

/// A sky box ready to be drawn. It keeps its pictures alive by itself.
pub struct GpuSkyBox {
    bind_group: wgpu::BindGroup,
}

/// Mirrors `SkyBoxUniform` in `shaders/sky.wgsl`.
#[repr(C)]
#[derive(Debug, Clone, Copy, PartialEq, bytemuck::Pod, bytemuck::Zeroable)]
struct SkyBoxUniform {
    half_extents: [f32; 4],
    drawn_faces: [u32; 4],
}

impl SkyBoxUniform {
    fn from_description(description: &SkyBoxDescription<'_>) -> Self {
        let drawn_face_bits = description.faces.iter().enumerate().filter(|(_, face)| face.is_some()).fold(0u32, |bits, (face_index, _)| bits | (1 << face_index));
        Self { half_extents: description.half_extents.extend(0.0).to_array(), drawn_faces: [drawn_face_bits, 0, 0, 0] }
    }
}

pub(crate) struct SkyBoxPass {
    pipeline: wgpu::RenderPipeline,
    sky_box_layout: wgpu::BindGroupLayout,
    /// The pictures end at their edges: neighboring faces must not bleed into each other.
    clamping_sampler: wgpu::Sampler,
    /// Bound in the place of faces that are not drawn (a binding can not stay empty).
    undrawn_face_texture: GpuTexture,
}

impl SkyBoxPass {
    const UNIFORM_BINDING: u32 = 0;
    const SAMPLER_BINDING: u32 = 1;
    const FIRST_FACE_BINDING: u32 = 2;

    pub(crate) fn new(context: &GpuContext, shared: &SharedBindings) -> Self {
        let device = &context.device;
        let mut layout_entries = vec![
            wgpu::BindGroupLayoutEntry { binding: Self::UNIFORM_BINDING, visibility: wgpu::ShaderStages::FRAGMENT, ty: wgpu::BindingType::Buffer { ty: wgpu::BufferBindingType::Uniform, has_dynamic_offset: false, min_binding_size: None }, count: None },
            wgpu::BindGroupLayoutEntry { binding: Self::SAMPLER_BINDING, visibility: wgpu::ShaderStages::FRAGMENT, ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering), count: None },
        ];
        layout_entries.extend((0..SKY_BOX_FACE_COUNT as u32).map(|face_index| wgpu::BindGroupLayoutEntry {
            binding: Self::FIRST_FACE_BINDING + face_index,
            visibility: wgpu::ShaderStages::FRAGMENT,
            ty: wgpu::BindingType::Texture { sample_type: wgpu::TextureSampleType::Float { filterable: true }, view_dimension: wgpu::TextureViewDimension::D2, multisampled: false },
            count: None,
        }));
        let sky_box_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor { label: Some("sky box layout"), entries: &layout_entries });

        let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor { label: Some("sky box shader"), source: world_shader_source!("shaders/sky.wgsl") });
        let pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor { label: Some("sky box pipeline layout"), bind_group_layouts: &[Some(&shared.frame_layout), Some(&sky_box_layout)], immediate_size: 0 });
        let pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("sky box pipeline"),
            layout: Some(&pipeline_layout),
            vertex: wgpu::VertexState { module: &shader, entry_point: Some("vertex_main"), compilation_options: Default::default(), buffers: &[] },
            primitive: wgpu::PrimitiveState::default(),
            // Drawn first; leaves the depth buffer untouched so everything else is in front of it.
            depth_stencil: Some(depth_state(false, wgpu::CompareFunction::Always)),
            multisample: wgpu::MultisampleState::default(),
            fragment: Some(wgpu::FragmentState {
                module: &shader,
                entry_point: Some("fragment_main"),
                compilation_options: Default::default(),
                targets: &[Some(wgpu::ColorTargetState { format: context.color_format(), blend: None, write_mask: wgpu::ColorWrites::ALL })],
            }),
            multiview_mask: None,
            cache: None,
        });
        let clamping_sampler = device.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("sky box sampler"),
            address_mode_u: wgpu::AddressMode::ClampToEdge,
            address_mode_v: wgpu::AddressMode::ClampToEdge,
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            ..Default::default()
        });
        let undrawn_face_texture = GpuTexture::solid_color(device, &context.queue, "undrawn sky box face", [0, 0, 0, 255]);
        Self { pipeline, sky_box_layout, clamping_sampler, undrawn_face_texture }
    }

    pub(crate) fn create_sky_box(&self, context: &GpuContext, description: &SkyBoxDescription<'_>) -> GpuSkyBox {
        let device = &context.device;
        let uniform_buffer = device.create_buffer_init(&wgpu::util::BufferInitDescriptor { label: Some("sky box uniform"), contents: bytemuck::bytes_of(&SkyBoxUniform::from_description(description)), usage: wgpu::BufferUsages::UNIFORM });
        let mut entries = vec![
            wgpu::BindGroupEntry { binding: Self::UNIFORM_BINDING, resource: uniform_buffer.as_entire_binding() },
            wgpu::BindGroupEntry { binding: Self::SAMPLER_BINDING, resource: wgpu::BindingResource::Sampler(&self.clamping_sampler) },
        ];
        entries.extend(description.faces.iter().zip(Self::FIRST_FACE_BINDING..).map(|(face, binding)| wgpu::BindGroupEntry { binding, resource: wgpu::BindingResource::TextureView(&face.unwrap_or(&self.undrawn_face_texture).view) }));
        GpuSkyBox { bind_group: device.create_bind_group(&wgpu::BindGroupDescriptor { label: Some("sky box"), layout: &self.sky_box_layout, entries: &entries }) }
    }

    pub(crate) fn draw(&self, render_pass: &mut wgpu::RenderPass<'_>, shared: &SharedBindings, sky_box: &GpuSkyBox) {
        render_pass.set_pipeline(&self.pipeline);
        render_pass.set_bind_group(0, &shared.frame_bind_group, &[]);
        render_pass.set_bind_group(1, &sky_box.bind_group, &[]);
        render_pass.draw(0..3, 0..1);
    }
}

#[cfg(test)]
#[path = "../../../../tests/unit/client/render/sky_box.rs"]
mod tests;
