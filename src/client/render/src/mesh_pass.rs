//! The pass that draws lit, textured meshes.

use glam::Mat4;

use crate::draw_list::{AlphaMode, MeshDraw};
use crate::gpu_context::GpuContext;
use crate::mesh::MeshVertex;
use crate::shadow_maps::DepthPipelineDescription;
use crate::shared_bindings::{DrawUniformPool, SharedBindings, depth_state, world_shader_source};
use crate::visibility::ViewVolume;

/// Mirrors `ObjectUniform` in `shaders/mesh.wgsl`. The skinned mesh pass uses the same uniform (its shader builds on
/// `mesh.wgsl`).
#[repr(C)]
#[derive(Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
pub(crate) struct ObjectUniform {
    model: [[f32; 4]; 4],
    normal_matrix: [[f32; 4]; 4],
    tint: [f32; 4],
    parameters: [f32; 4],
    shine: [f32; 4],
}

impl ObjectUniform {
    /// `bone_palette_range` is where a skinned draw's bone matrices are in the frame's palette (first matrix,
    /// matrix count); rigid draws pass `(0, 0)`. Both travel as floats, exact up to 2^24 matrices.
    pub(crate) fn new(model_matrix: Mat4, tint: [f32; 4], alpha_mode: AlphaMode, bone_palette_range: (u32, u32)) -> Self {
        Self {
            model: model_matrix.to_cols_array_2d(),
            normal_matrix: normal_matrix(model_matrix).to_cols_array_2d(),
            tint,
            parameters: [alpha_mode.cutoff(), bone_palette_range.0 as f32, bone_palette_range.1 as f32, 0.0],
            shine: [0.0; 4],
        }
    }

    /// The same uniform for a surface that mirrors a sphere map with the given power (skinned draws only).
    pub(crate) fn with_shine(mut self, power: f32, sphere_map_index: usize) -> Self {
        self.shine = [power, sphere_map_index as f32, 0.0, 0.0];
        self
    }

    fn from_draw(draw: &MeshDraw<'_>) -> Self {
        Self::new(draw.model_matrix, draw.tint, draw.material.alpha_mode, (0, 0))
    }
}

/// The matrix that keeps normals perpendicular to their surface under `model_matrix` (its inverse transpose). A
/// matrix that can not be inverted leaves normals as they are.
pub(crate) fn normal_matrix(model_matrix: Mat4) -> Mat4 {
    if model_matrix.determinant().abs() > f32::EPSILON { model_matrix.inverse().transpose() } else { Mat4::IDENTITY }
}

/// What tells the pipeline of a kind of lit, textured mesh from another: its name, how its vertices come in, the
/// vertex shader that brings them to the world, the fragment shader that lights them and which faces are drawn.
/// Depth handling and the color target are the same.
pub(crate) struct LitMeshPipelineDescription<'description> {
    pub(crate) label: &'static str,
    pub(crate) layout: &'description wgpu::PipelineLayout,
    pub(crate) shader: &'description wgpu::ShaderModule,
    pub(crate) vertex_entry_point: &'static str,
    pub(crate) vertex_buffer_layout: wgpu::VertexBufferLayout<'static>,
    pub(crate) fragment_entry_point: &'static str,
    /// The faces left out; `None` draws both sides.
    pub(crate) cull_mode: Option<wgpu::Face>,
}

pub(crate) fn create_lit_mesh_pipeline(context: &GpuContext, description: LitMeshPipelineDescription<'_>) -> wgpu::RenderPipeline {
    context.device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
        label: Some(description.label),
        layout: Some(description.layout),
        vertex: wgpu::VertexState { module: description.shader, entry_point: Some(description.vertex_entry_point), compilation_options: Default::default(), buffers: &[Some(description.vertex_buffer_layout)] },
        // The game's models wind their front faces counter-clockwise in its right-handed world (the old client
        // culls `D3DCULL_CW` after `LookAtRH`).
        primitive: wgpu::PrimitiveState { front_face: wgpu::FrontFace::Ccw, cull_mode: description.cull_mode, ..Default::default() },
        depth_stencil: Some(depth_state(true, wgpu::CompareFunction::Less)),
        multisample: wgpu::MultisampleState::default(),
        fragment: Some(wgpu::FragmentState {
            module: description.shader,
            entry_point: Some(description.fragment_entry_point),
            compilation_options: Default::default(),
            targets: &[Some(wgpu::ColorTargetState { format: context.color_format(), blend: None, write_mask: wgpu::ColorWrites::ALL })],
        }),
        multiview_mask: None,
        cache: None,
    })
}

/// Shadows are cast by both sides of a mesh: walls and roofs are often single sheets.
pub(crate) const SHADOW_CULL_MODE: Option<wgpu::Face> = None;

pub(crate) struct MeshPass {
    pipeline: wgpu::RenderPipeline,
    /// Draws the meshes into a shadow map.
    shadow_pipeline: wgpu::RenderPipeline,
    object_uniforms: DrawUniformPool<ObjectUniform>,
}

impl MeshPass {
    pub(crate) fn new(context: &GpuContext, shared: &SharedBindings) -> Self {
        let device = &context.device;
        let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor { label: Some("mesh shader"), source: world_shader_source!("shaders/mesh.wgsl") });
        let pipeline_layout = shared.pipeline_layout(device, "mesh pipeline layout", &[]);
        let pipeline = create_lit_mesh_pipeline(context, LitMeshPipelineDescription { label: "mesh pipeline", layout: &pipeline_layout, shader: &shader, vertex_entry_point: "vertex_main", vertex_buffer_layout: MeshVertex::buffer_layout(), fragment_entry_point: "fragment_main", cull_mode: Some(wgpu::Face::Back) });
        let shadow_pipeline = shared.shadow_maps.create_depth_pipeline(
            device,
            DepthPipelineDescription {
                label: "mesh shadow pipeline",
                shader_source: include_str!("shaders/shadow_mesh.wgsl"),
                vertex_entry_point: "vertex_main",
                vertex_buffer_layouts: &[MeshVertex::buffer_layout()],
                fragment_entry_point: None,
                geometry_layouts: &[DrawUniformPool::<ObjectUniform>::layout(shared)],
                cull_mode: SHADOW_CULL_MODE,
            },
        );
        Self { pipeline, shadow_pipeline, object_uniforms: DrawUniformPool::new(context, shared, "mesh object uniforms") }
    }

    /// Uploads the draws' uniforms before the render pass begins.
    pub(crate) fn prepare(&mut self, context: &GpuContext, shared: &SharedBindings, draws: &[MeshDraw<'_>]) {
        let uniforms: Vec<ObjectUniform> = draws.iter().map(ObjectUniform::from_draw).collect();
        self.object_uniforms.upload(context, shared, &uniforms);
    }

    /// Issues the draws [`prepare`](Self::prepare) was called with, in the same order; those `camera_volume` cannot show
    /// are left out.
    pub(crate) fn draw(&self, render_pass: &mut wgpu::RenderPass<'_>, shared: &SharedBindings, camera_volume: &ViewVolume, draws: &[MeshDraw<'_>]) {
        if draws.is_empty() {
            return;
        }
        render_pass.set_pipeline(&self.pipeline);
        render_pass.set_bind_group(0, &shared.frame_bind_group, &[]);
        for (index, draw) in draws.iter().enumerate() {
            let index_range = draw.index_range.start.min(draw.mesh.index_count())..draw.index_range.end.min(draw.mesh.index_count());
            if index_range.is_empty() || !camera_volume.may_show(&draw.mesh.bounds, &draw.model_matrix) {
                continue;
            }
            self.object_uniforms.bind(render_pass, index);
            render_pass.set_bind_group(2, &draw.material.bind_group, &[]);
            render_pass.set_vertex_buffer(0, draw.mesh.vertex_buffer.slice(..));
            render_pass.set_index_buffer(draw.mesh.index_buffer.slice(..), wgpu::IndexFormat::Uint32);
            render_pass.draw_indexed(index_range, 0, 0..1);
        }
    }
}

impl MeshPass {
    /// Draws the meshes [`prepare`](Self::prepare) was called with into a shadow map, as seen from the light in
    /// `light_bind_group`. Cut-out parts of a texture cast a shadow like the rest of the mesh, as in the old client.
    /// Meshes outside the map's `light_volume` are left out.
    pub(crate) fn draw_shadow(&self, render_pass: &mut wgpu::RenderPass<'_>, light_bind_group: &wgpu::BindGroup, light_volume: &ViewVolume, draws: &[MeshDraw<'_>]) {
        if draws.is_empty() {
            return;
        }
        render_pass.set_pipeline(&self.shadow_pipeline);
        render_pass.set_bind_group(0, light_bind_group, &[]);
        for (index, draw) in draws.iter().enumerate() {
            let index_range = draw.index_range.start.min(draw.mesh.index_count())..draw.index_range.end.min(draw.mesh.index_count());
            if index_range.is_empty() || !light_volume.may_show(&draw.mesh.bounds, &draw.model_matrix) {
                continue;
            }
            self.object_uniforms.bind(render_pass, index);
            render_pass.set_vertex_buffer(0, draw.mesh.vertex_buffer.slice(..));
            render_pass.set_index_buffer(draw.mesh.index_buffer.slice(..), wgpu::IndexFormat::Uint32);
            render_pass.draw_indexed(index_range, 0, 0..1);
        }
    }
}

#[cfg(test)]
#[path = "../../../../tests/unit/client/render/mesh_pass.rs"]
mod tests;
