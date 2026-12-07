//! Water surfaces: flat, see-through meshes with a repeating texture, drawn after the opaque world.

use wgpu::util::DeviceExt;

use crate::draw_list::WaterDraw;
use crate::gpu_context::GpuContext;
use crate::shared_bindings::{DrawUniformPool, SharedBindings, depth_state, world_shader_source};

#[repr(C)]
#[derive(Debug, Clone, Copy, PartialEq, bytemuck::Pod, bytemuck::Zeroable)]
pub struct WaterVertex {
    /// Relative to the mesh's origin, in world axes.
    pub position: [f32; 3],
    /// 0 = invisible, 1 = hides the ground completely.
    pub opacity: f32,
}

impl WaterVertex {
    const ATTRIBUTES: [wgpu::VertexAttribute; 2] = wgpu::vertex_attr_array![0 => Float32x3, 1 => Float32];
}

pub struct GpuWaterMesh {
    vertex_buffer: wgpu::Buffer,
    index_buffer: wgpu::Buffer,
    index_count: u32,
    memory_bytes: u64,
}

impl GpuWaterMesh {
    pub fn new(device: &wgpu::Device, label: &str, vertices: &[WaterVertex], indices: &[u32]) -> Self {
        let vertex_buffer = device.create_buffer_init(&wgpu::util::BufferInitDescriptor { label: Some(label), contents: bytemuck::cast_slice(vertices), usage: wgpu::BufferUsages::VERTEX });
        let index_buffer = device.create_buffer_init(&wgpu::util::BufferInitDescriptor { label: Some(label), contents: bytemuck::cast_slice(indices), usage: wgpu::BufferUsages::INDEX });
        Self { vertex_buffer, index_buffer, index_count: indices.len() as u32, memory_bytes: (std::mem::size_of_val(vertices) + std::mem::size_of_val(indices)) as u64 }
    }

    pub fn triangle_count(&self) -> u32 {
        self.index_count / 3
    }

    pub fn memory_bytes(&self) -> u64 {
        self.memory_bytes
    }
}

/// Mirrors `WaterUniform` in `shaders/water.wgsl`.
#[repr(C)]
#[derive(Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
struct WaterUniform {
    origin: [f32; 4],
    texture_scale: [f32; 4],
}

pub(crate) struct WaterPass {
    pipeline: wgpu::RenderPipeline,
    water_uniforms: DrawUniformPool<WaterUniform>,
}

impl WaterPass {
    pub(crate) fn new(context: &GpuContext, shared: &SharedBindings) -> Self {
        let device = &context.device;
        let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor { label: Some("water shader"), source: world_shader_source!("shaders/water.wgsl") });
        let pipeline_layout = shared.pipeline_layout(device, "water pipeline layout", &[]);
        let pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("water pipeline"),
            layout: Some(&pipeline_layout),
            vertex: wgpu::VertexState {
                module: &shader,
                entry_point: Some("vertex_main"),
                compilation_options: Default::default(),
                buffers: &[Some(wgpu::VertexBufferLayout { array_stride: size_of::<WaterVertex>() as wgpu::BufferAddress, step_mode: wgpu::VertexStepMode::Vertex, attributes: &WaterVertex::ATTRIBUTES })],
            },
            // Seen from above and from below, and never hiding what is drawn after it (the old client: no culling,
            // depth writes off, alpha blending).
            primitive: wgpu::PrimitiveState { cull_mode: None, ..Default::default() },
            depth_stencil: Some(depth_state(false, wgpu::CompareFunction::Less)),
            multisample: wgpu::MultisampleState::default(),
            fragment: Some(wgpu::FragmentState {
                module: &shader,
                entry_point: Some("fragment_main"),
                compilation_options: Default::default(),
                targets: &[Some(wgpu::ColorTargetState { format: context.color_format(), blend: Some(wgpu::BlendState::ALPHA_BLENDING), write_mask: wgpu::ColorWrites::ALL })],
            }),
            multiview_mask: None,
            cache: None,
        });
        Self { pipeline, water_uniforms: DrawUniformPool::new(context, shared, "water uniforms") }
    }

    pub(crate) fn prepare(&mut self, context: &GpuContext, shared: &SharedBindings, draws: &[WaterDraw<'_>]) {
        let uniforms: Vec<WaterUniform> = draws.iter().map(|draw| WaterUniform { origin: draw.origin.extend(1.0).to_array(), texture_scale: [draw.texture_scale[0], draw.texture_scale[1], 0.0, 0.0] }).collect();
        self.water_uniforms.upload(context, shared, &uniforms);
    }

    pub(crate) fn draw(&self, render_pass: &mut wgpu::RenderPass<'_>, shared: &SharedBindings, draws: &[WaterDraw<'_>]) {
        if draws.is_empty() {
            return;
        }
        render_pass.set_pipeline(&self.pipeline);
        render_pass.set_bind_group(0, &shared.frame_bind_group, &[]);
        for (index, draw) in draws.iter().enumerate() {
            if draw.mesh.index_count == 0 {
                continue;
            }
            self.water_uniforms.bind(render_pass, index);
            render_pass.set_bind_group(2, &draw.material.bind_group, &[]);
            render_pass.set_vertex_buffer(0, draw.mesh.vertex_buffer.slice(..));
            render_pass.set_index_buffer(draw.mesh.index_buffer.slice(..), wgpu::IndexFormat::Uint32);
            render_pass.draw_indexed(0..draw.mesh.index_count, 0, 0..1);
        }
    }
}

#[cfg(test)]
#[path = "../../../../tests/unit/client/render/water.rs"]
mod tests;
