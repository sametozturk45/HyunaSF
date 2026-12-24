//! Tufts of grass around the played character: two crossed upright pictures per tuft, moving in the wind, cut out by
//! their texture and darkened by the shadow maps. Where tufts stand is not known here; they come in as plain places.
//!
//! The old client's `CMapOutdoor::RenderGrass` (`GameLib/MapOutdoorCharacterShadow.cpp`) with its shaders
//! `GameShaders/Vertex/Grass.hlsl` and `GameShaders/Pixel/Grass.hlsl`. Grass throws no shadow.

use std::ops::Range;

use glam::{Mat4, Vec3};
use wgpu::util::DeviceExt;

use crate::draw_list::FrameView;
use crate::gpu_context::GpuContext;
use crate::renderer::MeshMaterial;
use crate::shared_bindings::{SharedBindings, depth_state, world_shader_source};
use crate::visibility::{BoundingBox, ViewVolume};

/// Tufts farther than this from the character are not drawn, in centimetres (`radius` of `RenderGrass`).
pub const GRASS_SIGHT_DISTANCE: f32 = 8_000.0;
/// Radians the sway goes on per second (the old client: milliseconds x 0.0012).
const SWAY_RADIANS_PER_SECOND: f64 = 1.2;
/// How far a tuft reaches from its place in any direction: its height of 160 and the strongest wind.
const TUFT_REACH: f32 = 230.0;
/// Two crossed rectangles of two triangles each, made in the vertex shader.
const VERTICES_PER_TUFT: u32 = 12;

/// The frame's wind and light of the grass.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct GrassView {
    /// Where the played character stands: grass right around it lies flat and still, and it is a little darker nearby
    /// than far away.
    pub character_position: Vec3,
    /// The farthest the wind moves a tuft, in centimetres.
    pub wind_strength: f32,
    /// Light on the grass: `ambient_color + texture x light_color`, times the texture.
    pub light_color: [f32; 3],
    pub ambient_color: [f32; 3],
}

impl Default for GrassView {
    /// Still air; about the textures' own colors.
    fn default() -> Self {
        Self { character_position: Vec3::ZERO, wind_strength: 0.0, light_color: [0.0; 3], ambient_color: [1.0; 3] }
    }
}

/// The places of tufts: one world position (of the middle of the tuft's lower edge) per tuft.
pub struct GpuGrassInstances {
    buffer: wgpu::Buffer,
    count: u32,
    bounds: BoundingBox,
}

impl GpuGrassInstances {
    const ATTRIBUTES: [wgpu::VertexAttribute; 1] = wgpu::vertex_attr_array![0 => Float32x3];

    pub fn new(device: &wgpu::Device, label: &str, positions: &[Vec3]) -> Self {
        let bounds = BoundingBox::around(positions.iter().copied()).grown_by(TUFT_REACH);
        let positions: Vec<[f32; 3]> = positions.iter().map(Vec3::to_array).collect();
        Self { buffer: device.create_buffer_init(&wgpu::util::BufferInitDescriptor { label: Some(label), contents: bytemuck::cast_slice(&positions), usage: wgpu::BufferUsages::VERTEX }), count: positions.len() as u32, bounds }
    }

    pub fn count(&self) -> u32 {
        self.count
    }

    fn buffer_layout() -> wgpu::VertexBufferLayout<'static> {
        wgpu::VertexBufferLayout { array_stride: size_of::<[f32; 3]>() as wgpu::BufferAddress, step_mode: wgpu::VertexStepMode::Instance, attributes: &Self::ATTRIBUTES }
    }
}

/// Draw the tufts of `instances` that lie in `instance_range` with one picture.
pub struct GrassDraw<'resources> {
    pub instances: &'resources GpuGrassInstances,
    pub instance_range: Range<u32>,
    /// The tufts' picture. Its alpha mode is not looked at: grass has its own rule for what is cut out.
    pub material: &'resources MeshMaterial,
}

/// Mirrors `GrassUniform` in `shaders/grass.wgsl`.
#[repr(C)]
#[derive(Debug, Clone, Copy, PartialEq, bytemuck::Pod, bytemuck::Zeroable)]
struct GrassUniform {
    character_position: [f32; 4],
    light_color: [f32; 4],
    ambient_color: [f32; 4],
    /// Wind strength, sway angle, sight distance, unused.
    parameters: [f32; 4],
}

impl GrassUniform {
    fn from_view(view: &FrameView) -> Self {
        let extended = |color: [f32; 3]| [color[0], color[1], color[2], 1.0];
        // Only sines and cosines of the angle are taken: the remainder keeps it exact however long the game runs.
        let sway_angle = (f64::from(view.elapsed_seconds) * SWAY_RADIANS_PER_SECOND).rem_euclid(std::f64::consts::TAU) as f32;
        Self {
            character_position: view.grass.character_position.extend(1.0).to_array(),
            light_color: extended(view.grass.light_color),
            ambient_color: extended(view.grass.ambient_color),
            parameters: [view.grass.wind_strength, sway_angle, GRASS_SIGHT_DISTANCE, 0.0],
        }
    }
}

pub(crate) struct GrassPass {
    pipeline: wgpu::RenderPipeline,
    uniform_buffer: wgpu::Buffer,
    /// Group 1 of the pipeline: the wind, the character's place and the light of grass.
    uniform_bind_group: wgpu::BindGroup,
}

impl GrassPass {
    pub(crate) fn new(context: &GpuContext, shared: &SharedBindings) -> Self {
        let device = &context.device;
        let uniform_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("grass layout"),
            entries: &[wgpu::BindGroupLayoutEntry { binding: 0, visibility: wgpu::ShaderStages::VERTEX | wgpu::ShaderStages::FRAGMENT, ty: wgpu::BindingType::Buffer { ty: wgpu::BufferBindingType::Uniform, has_dynamic_offset: false, min_binding_size: None }, count: None }],
        });
        let uniform_buffer = device.create_buffer(&wgpu::BufferDescriptor { label: Some("grass uniform"), size: size_of::<GrassUniform>() as wgpu::BufferAddress, usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST, mapped_at_creation: false });
        let uniform_bind_group = device.create_bind_group(&wgpu::BindGroupDescriptor { label: Some("grass bind group"), layout: &uniform_layout, entries: &[wgpu::BindGroupEntry { binding: 0, resource: uniform_buffer.as_entire_binding() }] });
        let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor { label: Some("grass shader"), source: world_shader_source!("shaders/grass.wgsl") });
        let pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor { label: Some("grass pipeline layout"), bind_group_layouts: &[Some(&shared.frame_layout), Some(&uniform_layout), Some(&shared.material_layout)], immediate_size: 0 });
        let pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("grass pipeline"),
            layout: Some(&pipeline_layout),
            vertex: wgpu::VertexState { module: &shader, entry_point: Some("vertex_main"), compilation_options: Default::default(), buffers: &[Some(GpuGrassInstances::buffer_layout())] },
            // Single sheets seen from both sides (the old client draws them with `D3DCULL_NONE`).
            primitive: wgpu::PrimitiveState { cull_mode: None, ..Default::default() },
            depth_stencil: Some(depth_state(true, wgpu::CompareFunction::Less)),
            multisample: wgpu::MultisampleState::default(),
            fragment: Some(wgpu::FragmentState { module: &shader, entry_point: Some("fragment_main"), compilation_options: Default::default(), targets: &[Some(wgpu::ColorTargetState { format: context.color_format(), blend: None, write_mask: wgpu::ColorWrites::ALL })] }),
            multiview_mask: None,
            cache: None,
        });
        Self { pipeline, uniform_buffer, uniform_bind_group }
    }

    pub(crate) fn prepare(&self, context: &GpuContext, view: &FrameView, draws: &[GrassDraw<'_>]) {
        if !draws.is_empty() {
            context.queue.write_buffer(&self.uniform_buffer, 0, bytemuck::bytes_of(&GrassUniform::from_view(view)));
        }
    }

    /// Issues the draws in their order; groups of tufts `camera_volume` cannot show are left out.
    pub(crate) fn draw(&self, render_pass: &mut wgpu::RenderPass<'_>, shared: &SharedBindings, camera_volume: &ViewVolume, draws: &[GrassDraw<'_>]) {
        if draws.is_empty() {
            return;
        }
        render_pass.set_pipeline(&self.pipeline);
        render_pass.set_bind_group(0, &shared.frame_bind_group, &[]);
        render_pass.set_bind_group(1, &self.uniform_bind_group, &[]);
        for draw in draws {
            let instance_range = draw.instance_range.start..draw.instance_range.end.min(draw.instances.count);
            if instance_range.is_empty() || !camera_volume.may_show(&draw.instances.bounds, &Mat4::IDENTITY) {
                continue;
            }
            render_pass.set_bind_group(2, &draw.material.bind_group, &[]);
            render_pass.set_vertex_buffer(0, draw.instances.buffer.slice(..));
            render_pass.draw(0..VERTICES_PER_TUFT, instance_range);
        }
    }
}

#[cfg(test)]
#[path = "../../../../tests/unit/client/render/grass.rs"]
mod tests;
