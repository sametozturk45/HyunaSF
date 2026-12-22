//! The frame's two shadow maps on the GPU: their depth images, the light each one is drawn with, and the depth-only
//! pipelines the world passes draw their geometry into them with. Where the maps look from is decided by
//! [`ShadowView`]; how surfaces read them is in `shaders/frame.wgsl`.

use glam::Mat4;

use crate::gpu_context::GpuContext;
use crate::shadow::{SHADOW_MAP_SIDE, ShadowView};
use crate::shared_bindings::depth_state;

/// Which of the frame's shadow maps.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum ShadowCascade {
    /// The large map around the camera's target.
    Wide,
    /// The small, sharp map around the player.
    Local,
}

impl ShadowCascade {
    pub(crate) const ALL: [Self; 2] = [Self::Wide, Self::Local];

    /// World space to this map's clip space.
    pub(crate) fn view_projection(self, view: &ShadowView) -> Mat4 {
        match self {
            Self::Wide => view.wide_view_projection,
            Self::Local => view.local_view_projection,
        }
    }

    fn label(self) -> &'static str {
        match self {
            Self::Wide => "wide shadow map",
            Self::Local => "local shadow map",
        }
    }
}

/// Mirrors `ShadowLightUniform` in `shaders/shadow_light.wgsl`.
#[repr(C)]
#[derive(Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
struct ShadowLightUniform {
    view_projection: [[f32; 4]; 4],
}

/// One shadow map: the image and the light it is drawn with.
struct ShadowMap {
    depth_view: wgpu::TextureView,
    light_buffer: wgpu::Buffer,
    light_bind_group: wgpu::BindGroup,
}

/// What tells a depth-only pipeline of one kind of geometry from another.
pub(crate) struct DepthPipelineDescription<'description> {
    pub(crate) label: &'static str,
    /// WGSL that follows `shaders/shadow_light.wgsl`.
    pub(crate) shader_source: &'description str,
    pub(crate) vertex_entry_point: &'static str,
    /// One layout per vertex buffer the geometry binds (a second one carries per instance data).
    pub(crate) vertex_buffer_layouts: &'description [wgpu::VertexBufferLayout<'static>],
    /// Set for geometry with cut-out textures: the fragment shader that discards the pixels casting no shadow.
    /// `None` writes depth for every pixel without running a fragment shader.
    pub(crate) fragment_entry_point: Option<&'static str>,
    /// The per-draw uniform layout (group 1) and whatever the geometry needs after it.
    pub(crate) geometry_layouts: &'description [&'description wgpu::BindGroupLayout],
    pub(crate) cull_mode: Option<wgpu::Face>,
}

pub(crate) struct ShadowMaps {
    /// Group 0 of every depth-only pipeline: the light's view projection.
    light_layout: wgpu::BindGroupLayout,
    wide: ShadowMap,
    local: ShadowMap,
}

impl ShadowMaps {
    pub(crate) fn new(device: &wgpu::Device) -> Self {
        let light_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("shadow light layout"),
            entries: &[wgpu::BindGroupLayoutEntry { binding: 0, visibility: wgpu::ShaderStages::VERTEX, ty: wgpu::BindingType::Buffer { ty: wgpu::BufferBindingType::Uniform, has_dynamic_offset: false, min_binding_size: None }, count: None }],
        });
        let create_map = |cascade: ShadowCascade| {
            let texture = device.create_texture(&wgpu::TextureDescriptor {
                label: Some(cascade.label()),
                size: wgpu::Extent3d { width: SHADOW_MAP_SIDE, height: SHADOW_MAP_SIDE, depth_or_array_layers: 1 },
                mip_level_count: 1,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                format: GpuContext::DEPTH_FORMAT,
                usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TEXTURE_BINDING,
                view_formats: &[],
            });
            let light_buffer = device.create_buffer(&wgpu::BufferDescriptor { label: Some(cascade.label()), size: size_of::<ShadowLightUniform>() as wgpu::BufferAddress, usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST, mapped_at_creation: false });
            let light_bind_group = device.create_bind_group(&wgpu::BindGroupDescriptor { label: Some(cascade.label()), layout: &light_layout, entries: &[wgpu::BindGroupEntry { binding: 0, resource: light_buffer.as_entire_binding() }] });
            ShadowMap { depth_view: texture.create_view(&wgpu::TextureViewDescriptor::default()), light_buffer, light_bind_group }
        };
        let (wide, local) = (create_map(ShadowCascade::Wide), create_map(ShadowCascade::Local));
        Self { light_layout, wide, local }
    }

    fn map(&self, cascade: ShadowCascade) -> &ShadowMap {
        match cascade {
            ShadowCascade::Wide => &self.wide,
            ShadowCascade::Local => &self.local,
        }
    }

    /// The image of a shadow map, for the shaders that read it.
    pub(crate) fn depth_view(&self, cascade: ShadowCascade) -> &wgpu::TextureView {
        &self.map(cascade).depth_view
    }

    /// The light a shadow map is drawn with: group 0 of the depth-only pipelines.
    pub(crate) fn light_bind_group(&self, cascade: ShadowCascade) -> &wgpu::BindGroup {
        &self.map(cascade).light_bind_group
    }

    /// Uploads where the frame's shadow maps look from.
    pub(crate) fn upload(&self, queue: &wgpu::Queue, view: &ShadowView) {
        for cascade in ShadowCascade::ALL {
            queue.write_buffer(&self.map(cascade).light_buffer, 0, bytemuck::bytes_of(&ShadowLightUniform { view_projection: cascade.view_projection(view).to_cols_array_2d() }));
        }
    }

    /// Starts drawing a shadow map from scratch: nothing in it but "nothing is in the way of the light".
    pub(crate) fn begin_pass<'encoder>(&self, encoder: &'encoder mut wgpu::CommandEncoder, cascade: ShadowCascade) -> wgpu::RenderPass<'encoder> {
        encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some(cascade.label()),
            color_attachments: &[],
            depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment { view: &self.map(cascade).depth_view, depth_ops: Some(wgpu::Operations { load: wgpu::LoadOp::Clear(1.0), store: wgpu::StoreOp::Store }), stencil_ops: None }),
            timestamp_writes: None,
            occlusion_query_set: None,
            multiview_mask: None,
        })
    }

    /// A pipeline that draws one kind of geometry into a shadow map: depth only, no color.
    pub(crate) fn create_depth_pipeline(&self, device: &wgpu::Device, description: DepthPipelineDescription<'_>) -> wgpu::RenderPipeline {
        let source = format!("{}{}", include_str!("shaders/shadow_light.wgsl"), description.shader_source);
        let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor { label: Some(description.label), source: wgpu::ShaderSource::Wgsl(source.into()) });
        let mut layouts = vec![Some(&self.light_layout)];
        layouts.extend(description.geometry_layouts.iter().map(|layout| Some(*layout)));
        let layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor { label: Some(description.label), bind_group_layouts: &layouts, immediate_size: 0 });
        let vertex_buffer_layouts: Vec<Option<wgpu::VertexBufferLayout<'static>>> = description.vertex_buffer_layouts.iter().cloned().map(Some).collect();
        device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some(description.label),
            layout: Some(&layout),
            vertex: wgpu::VertexState { module: &shader, entry_point: Some(description.vertex_entry_point), compilation_options: Default::default(), buffers: &vertex_buffer_layouts },
            primitive: wgpu::PrimitiveState { front_face: wgpu::FrontFace::Ccw, cull_mode: description.cull_mode, ..Default::default() },
            depth_stencil: Some(depth_state(true, wgpu::CompareFunction::Less)),
            multisample: wgpu::MultisampleState::default(),
            // A shadow map has no color image: the fragment shader, when there is one, only discards.
            fragment: description.fragment_entry_point.map(|entry_point| wgpu::FragmentState { module: &shader, entry_point: Some(entry_point), compilation_options: Default::default(), targets: &[] }),
            multiview_mask: None,
            cache: None,
        })
    }
}

#[cfg(test)]
#[path = "../../../../tests/unit/client/render/shadow_maps.rs"]
mod tests;
