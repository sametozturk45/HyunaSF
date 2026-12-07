//! GPU bindings every world pass uses: the frame uniform (camera, light, fog), the "texture + sampler" material
//! layout, and the pool of per-draw uniforms selected with a dynamic offset.

use glam::Mat4;

use crate::draw_list::{AlphaMode, FrameView};
use crate::gpu_context::GpuContext;
use crate::renderer::MeshMaterial;
use crate::shadow_maps::{ShadowCascade, ShadowMaps};
use crate::texture::GpuTexture;

/// WGSL source of a world shader: the shared frame declarations followed by the pass's own code (one file, or
/// several where a pass builds on another pass's shader).
macro_rules! world_shader_source {
    ($($file:literal),+) => {
        wgpu::ShaderSource::Wgsl(concat!(include_str!("shaders/frame.wgsl"), $(include_str!($file)),+).into())
    };
}
pub(crate) use world_shader_source;

/// Mirrors `FrameUniform` in `shaders/frame.wgsl`.
#[repr(C)]
#[derive(Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
pub(crate) struct FrameUniform {
    view_projection: [[f32; 4]; 4],
    inverse_view_projection: [[f32; 4]; 4],
    camera_position: [f32; 4],
    direction_to_light: [f32; 4],
    light_color: [f32; 4],
    ambient_color: [f32; 4],
    fog_color: [f32; 4],
    fog_range: [f32; 4],
    character_direction_to_light: [f32; 4],
    character_light_color: [f32; 4],
    character_ambient_color: [f32; 4],
    terrain_direction_to_light: [f32; 4],
    terrain_light: [f32; 4],
    shadow_wide_view_projection: [[f32; 4]; 4],
    shadow_local_view_projection: [[f32; 4]; 4],
    shadow_parameters: [f32; 4],
    character_highlight: [f32; 4],
}

impl FrameUniform {
    pub(crate) fn from_view(view: &FrameView) -> Self {
        let extended = |color: [f32; 3], last: f32| [color[0], color[1], color[2], last];
        let view_projection = view.camera.view_projection_matrix();
        let inverse_view_projection = if view_projection.determinant().abs() > f32::MIN_POSITIVE { view_projection.inverse() } else { Mat4::IDENTITY };
        let (fog_color, fog_range) = match &view.fog {
            Some(fog) => (extended(fog.color, 1.0), [fog.near_distance, fog.far_distance, 1.0, 0.0]),
            None => ([0.0; 4], [0.0, 1.0, 0.0, 0.0]),
        };
        Self {
            view_projection: view_projection.to_cols_array_2d(),
            inverse_view_projection: inverse_view_projection.to_cols_array_2d(),
            camera_position: view.camera.pose.eye.extend(1.0).to_array(),
            direction_to_light: view.light.direction_to_light.extend(0.0).to_array(),
            light_color: extended(view.light.color, 1.0),
            ambient_color: extended(view.light.ambient_color, 1.0),
            fog_color,
            fog_range,
            character_direction_to_light: view.character_light.direction_to_light.extend(0.0).to_array(),
            character_light_color: extended(view.character_light.color, 1.0),
            character_ambient_color: extended(view.character_light.ambient_color, 1.0),
            terrain_direction_to_light: view.terrain_light.direction_to_light.extend(0.0).to_array(),
            terrain_light: [view.terrain_light.base_intensity, view.terrain_light.diffuse_intensity, view.terrain_light.power, 0.0],
            shadow_wide_view_projection: view.shadows.map_or(Mat4::IDENTITY, |shadows| shadows.wide_view_projection).to_cols_array_2d(),
            shadow_local_view_projection: view.shadows.map_or(Mat4::IDENTITY, |shadows| shadows.local_view_projection).to_cols_array_2d(),
            shadow_parameters: [if view.shadows.is_some() { 1.0 } else { 0.0 }, 0.0, 0.0, 0.0],
            character_highlight: extended(view.character_highlight_color, sphere_map_shift(view.elapsed_seconds)),
        }
    }
}

/// How far the sphere maps of shiny equipment have slid after `elapsed_seconds`: the old client adds half the time
/// in seconds to their texture coordinates (`SpecularTrans` in `ShadowMap.hlsl`). The textures repeat, so only the
/// fraction matters; sending the fraction keeps it exact however long the game runs.
pub(crate) fn sphere_map_shift(elapsed_seconds: f32) -> f32 {
    (f64::from(elapsed_seconds) * 0.5).rem_euclid(1.0) as f32
}

/// Byte distance between two draws' uniforms in a shared buffer: the uniform's size rounded up to the device's
/// offset alignment.
pub(crate) fn aligned_stride(size: u64, alignment: u64) -> u64 {
    size.div_ceil(alignment.max(1)) * alignment.max(1)
}

fn uniform_layout_entry(has_dynamic_offset: bool) -> wgpu::BindGroupLayoutEntry {
    wgpu::BindGroupLayoutEntry {
        binding: 0,
        visibility: wgpu::ShaderStages::VERTEX | wgpu::ShaderStages::FRAGMENT,
        ty: wgpu::BindingType::Buffer { ty: wgpu::BufferBindingType::Uniform, has_dynamic_offset, min_binding_size: None },
        count: None,
    }
}

/// What the passes share. Created once by the renderer.
pub(crate) struct SharedBindings {
    pub(crate) frame_layout: wgpu::BindGroupLayout,
    frame_uniform_buffer: wgpu::Buffer,
    pub(crate) frame_bind_group: wgpu::BindGroup,
    /// Layout of a per-draw uniform with a dynamic offset (see [`DrawUniformPool`]).
    pub(crate) draw_uniform_layout: wgpu::BindGroupLayout,
    /// Layout of a material: binding 0 texture, binding 1 sampler.
    pub(crate) material_layout: wgpu::BindGroupLayout,
    /// World textures repeat (texture coordinates outside 0..1 are common) and are filtered across mip levels.
    pub(crate) repeating_sampler: wgpu::Sampler,
    /// The frame's shadow maps; their images are part of the frame bind group.
    pub(crate) shadow_maps: ShadowMaps,
}

impl SharedBindings {
    const ANISOTROPY: u16 = 8;

    pub(crate) fn new(context: &GpuContext) -> Self {
        let device = &context.device;
        let shadow_map_entry = |binding: u32| wgpu::BindGroupLayoutEntry { binding, visibility: wgpu::ShaderStages::FRAGMENT, ty: wgpu::BindingType::Texture { sample_type: wgpu::TextureSampleType::Depth, view_dimension: wgpu::TextureViewDimension::D2, multisampled: false }, count: None };
        let frame_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor { label: Some("frame layout"), entries: &[uniform_layout_entry(false), shadow_map_entry(1), shadow_map_entry(2)] });
        let shadow_maps = ShadowMaps::new(device);
        let draw_uniform_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor { label: Some("draw uniform layout"), entries: &[uniform_layout_entry(true)] });
        let material_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("material layout"),
            entries: &[
                wgpu::BindGroupLayoutEntry {
                    binding: 0,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Texture { sample_type: wgpu::TextureSampleType::Float { filterable: true }, view_dimension: wgpu::TextureViewDimension::D2, multisampled: false },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry { binding: 1, visibility: wgpu::ShaderStages::FRAGMENT, ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering), count: None },
            ],
        });
        let frame_uniform_buffer = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("frame uniform"),
            size: size_of::<FrameUniform>() as wgpu::BufferAddress,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let frame_bind_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("frame bind group"),
            layout: &frame_layout,
            entries: &[
                wgpu::BindGroupEntry { binding: 0, resource: frame_uniform_buffer.as_entire_binding() },
                wgpu::BindGroupEntry { binding: 1, resource: wgpu::BindingResource::TextureView(shadow_maps.depth_view(ShadowCascade::Wide)) },
                wgpu::BindGroupEntry { binding: 2, resource: wgpu::BindingResource::TextureView(shadow_maps.depth_view(ShadowCascade::Local)) },
            ],
        });
        let repeating_sampler = device.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("repeating sampler"),
            address_mode_u: wgpu::AddressMode::Repeat,
            address_mode_v: wgpu::AddressMode::Repeat,
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            mipmap_filter: wgpu::MipmapFilterMode::Linear,
            anisotropy_clamp: Self::ANISOTROPY,
            ..Default::default()
        });
        Self { frame_layout, frame_uniform_buffer, frame_bind_group, draw_uniform_layout, material_layout, repeating_sampler, shadow_maps }
    }

    /// Uploads the frame's camera, light and fog, and where its shadow maps look from.
    pub(crate) fn prepare(&self, context: &GpuContext, view: &FrameView) {
        context.queue.write_buffer(&self.frame_uniform_buffer, 0, bytemuck::bytes_of(&FrameUniform::from_view(view)));
        if let Some(shadows) = &view.shadows {
            self.shadow_maps.upload(&context.queue, shadows);
        }
    }

    pub(crate) fn create_material(&self, device: &wgpu::Device, texture: &GpuTexture, alpha_mode: AlphaMode) -> MeshMaterial {
        let bind_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("material"),
            layout: &self.material_layout,
            entries: &[wgpu::BindGroupEntry { binding: 0, resource: wgpu::BindingResource::TextureView(&texture.view) }, wgpu::BindGroupEntry { binding: 1, resource: wgpu::BindingResource::Sampler(&self.repeating_sampler) }],
        });
        MeshMaterial { bind_group, alpha_mode }
    }

    /// The layout of a world pipeline: frame, per-draw uniform, material, then the pass's own groups.
    pub(crate) fn pipeline_layout(&self, device: &wgpu::Device, label: &str, additional_layouts: &[&wgpu::BindGroupLayout]) -> wgpu::PipelineLayout {
        self.pipeline_layout_with_material(device, label, &self.material_layout, additional_layouts)
    }

    /// As [`Self::pipeline_layout`] for a pass whose materials are laid out its own way.
    pub(crate) fn pipeline_layout_with_material(&self, device: &wgpu::Device, label: &str, material_layout: &wgpu::BindGroupLayout, additional_layouts: &[&wgpu::BindGroupLayout]) -> wgpu::PipelineLayout {
        let mut layouts = vec![Some(&self.frame_layout), Some(&self.draw_uniform_layout), Some(material_layout)];
        layouts.extend(additional_layouts.iter().map(|layout| Some(*layout)));
        device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor { label: Some(label), bind_group_layouts: &layouts, immediate_size: 0 })
    }
}

/// Every draw's uniform of one pass and frame, one after another in a single buffer; a draw selects its own with a
/// dynamic offset. Grows when a frame has more draws than before.
pub(crate) struct DrawUniformPool<Uniform> {
    label: &'static str,
    buffer: wgpu::Buffer,
    bind_group: wgpu::BindGroup,
    capacity: u64,
    stride: u64,
    uniform: std::marker::PhantomData<Uniform>,
}

impl<Uniform: bytemuck::Pod> DrawUniformPool<Uniform> {
    const INITIAL_CAPACITY: u64 = 256;

    pub(crate) fn new(context: &GpuContext, shared: &SharedBindings, label: &'static str) -> Self {
        let stride = aligned_stride(size_of::<Uniform>() as u64, u64::from(context.device.limits().min_uniform_buffer_offset_alignment));
        let (buffer, bind_group) = Self::create_storage(&context.device, &shared.draw_uniform_layout, label, Self::INITIAL_CAPACITY, stride);
        Self { label, buffer, bind_group, capacity: Self::INITIAL_CAPACITY, stride, uniform: std::marker::PhantomData }
    }

    fn create_storage(device: &wgpu::Device, layout: &wgpu::BindGroupLayout, label: &str, capacity: u64, stride: u64) -> (wgpu::Buffer, wgpu::BindGroup) {
        let buffer = device.create_buffer(&wgpu::BufferDescriptor { label: Some(label), size: capacity * stride, usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST, mapped_at_creation: false });
        let bind_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some(label),
            layout,
            entries: &[wgpu::BindGroupEntry { binding: 0, resource: wgpu::BindingResource::Buffer(wgpu::BufferBinding { buffer: &buffer, offset: 0, size: wgpu::BufferSize::new(size_of::<Uniform>() as u64) }) }],
        });
        (buffer, bind_group)
    }

    /// Uploads the uniforms of the frame's draws, in draw order.
    pub(crate) fn upload(&mut self, context: &GpuContext, shared: &SharedBindings, uniforms: &[Uniform]) {
        if uniforms.is_empty() {
            return;
        }
        if uniforms.len() as u64 > self.capacity {
            self.capacity = (uniforms.len() as u64).next_power_of_two();
            (self.buffer, self.bind_group) = Self::create_storage(&context.device, &shared.draw_uniform_layout, self.label, self.capacity, self.stride);
        }
        let stride = self.stride as usize;
        let mut bytes = vec![0u8; uniforms.len() * stride];
        for (index, uniform) in uniforms.iter().enumerate() {
            bytes[index * stride..index * stride + size_of::<Uniform>()].copy_from_slice(bytemuck::bytes_of(uniform));
        }
        context.queue.write_buffer(&self.buffer, 0, &bytes);
    }

    /// The layout of the pool's bind group: one uniform, selected with a dynamic offset.
    pub(crate) fn layout(shared: &SharedBindings) -> &wgpu::BindGroupLayout {
        &shared.draw_uniform_layout
    }

    /// Binds the uniform of draw number `draw_index` as group 1.
    pub(crate) fn bind(&self, render_pass: &mut wgpu::RenderPass<'_>, draw_index: usize) {
        render_pass.set_bind_group(1, &self.bind_group, &[(draw_index as u64 * self.stride) as wgpu::DynamicOffset]);
    }
}

/// The depth state of opaque world geometry.
pub(crate) fn depth_state(depth_write_enabled: bool, depth_compare: wgpu::CompareFunction) -> wgpu::DepthStencilState {
    wgpu::DepthStencilState { format: GpuContext::DEPTH_FORMAT, depth_write_enabled: Some(depth_write_enabled), depth_compare: Some(depth_compare), stencil: wgpu::StencilState::default(), bias: wgpu::DepthBiasState::default() }
}

#[cfg(test)]
#[path = "../../../../tests/unit/client/render/shared_bindings.rs"]
mod tests;
