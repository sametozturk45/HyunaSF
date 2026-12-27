//! The pass that draws lit, textured meshes.
//!
//! What fades in or out (`DrawList::draw_fading`) is drawn after everything solid, each body twice: first only into the depth
//! buffer, then blended where it is the nearest surface. So the world shows through the body, but not the body's own
//! inside and far side; the old client blends with depth writes on (`CActorInstance::BeginBlendRender`), where that
//! depends on the order of the triangles.

use std::ops::Range;

use glam::Mat4;

use crate::draw_list::{AlphaMode, MeshDraw, casts_shadow, is_solid};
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
        (self.shine[0], self.shine[1]) = (power, sphere_map_index as f32);
        self
    }

    /// The same uniform for a surface whose glossy parts catch the sun's glint, or not (skinned draws only).
    pub(crate) fn with_sun_glint(mut self, catches_sun_glint: bool) -> Self {
        self.shine[2] = if catches_sun_glint { 1.0 } else { 0.0 };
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
/// Depth handling and the color target are told by the [`MeshStage`].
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

/// What a lit, textured mesh is drawn for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum MeshStage {
    /// It covers what is behind it.
    Solid,
    /// A fading body, first step: only how near its nearest surface is.
    FadingDepth,
    /// A fading body, second step: its nearest surface, blended over the frame.
    FadingColor,
}

impl MeshStage {
    /// The steps a fading body is drawn in.
    pub(crate) const FADING: [Self; 2] = [Self::FadingDepth, Self::FadingColor];

    fn depth_state(self) -> wgpu::DepthStencilState {
        match self {
            Self::Solid | Self::FadingDepth => depth_state(true, wgpu::CompareFunction::Less),
            Self::FadingColor => depth_state(false, wgpu::CompareFunction::LessEqual),
        }
    }

    fn color_target(self, format: wgpu::TextureFormat) -> wgpu::ColorTargetState {
        let (blend, write_mask) = match self {
            Self::Solid => (None, wgpu::ColorWrites::ALL),
            Self::FadingDepth => (None, wgpu::ColorWrites::empty()),
            Self::FadingColor => (Some(wgpu::BlendState::ALPHA_BLENDING), wgpu::ColorWrites::ALL),
        };
        wgpu::ColorTargetState { format, blend, write_mask }
    }
}

/// The pipelines of one kind of lit, textured mesh.
pub(crate) struct LitMeshPipelines {
    solid: wgpu::RenderPipeline,
    fading_depth: wgpu::RenderPipeline,
    fading_color: wgpu::RenderPipeline,
}

impl LitMeshPipelines {
    pub(crate) fn new(context: &GpuContext, description: &LitMeshPipelineDescription<'_>) -> Self {
        let pipeline = |stage| create_lit_mesh_pipeline(context, description, stage);
        Self { solid: pipeline(MeshStage::Solid), fading_depth: pipeline(MeshStage::FadingDepth), fading_color: pipeline(MeshStage::FadingColor) }
    }

    pub(crate) fn of_stage(&self, stage: MeshStage) -> &wgpu::RenderPipeline {
        match stage {
            MeshStage::Solid => &self.solid,
            MeshStage::FadingDepth => &self.fading_depth,
            MeshStage::FadingColor => &self.fading_color,
        }
    }
}

fn create_lit_mesh_pipeline(context: &GpuContext, description: &LitMeshPipelineDescription<'_>, stage: MeshStage) -> wgpu::RenderPipeline {
    context.device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
        label: Some(description.label),
        layout: Some(description.layout),
        vertex: wgpu::VertexState { module: description.shader, entry_point: Some(description.vertex_entry_point), compilation_options: Default::default(), buffers: &[Some(description.vertex_buffer_layout.clone())] },
        // The game's models wind their front faces counter-clockwise in its right-handed world (the old client
        // culls `D3DCULL_CW` after `LookAtRH`).
        primitive: wgpu::PrimitiveState { front_face: wgpu::FrontFace::Ccw, cull_mode: description.cull_mode, ..Default::default() },
        depth_stencil: Some(stage.depth_state()),
        multisample: wgpu::MultisampleState::default(),
        fragment: Some(wgpu::FragmentState {
            module: description.shader,
            entry_point: Some(description.fragment_entry_point),
            compilation_options: Default::default(),
            targets: &[Some(stage.color_target(context.color_format()))],
        }),
        multiview_mask: None,
        cache: None,
    })
}

/// Shadows are cast by both sides of a mesh: walls and roofs are often single sheets.
pub(crate) const SHADOW_CULL_MODE: Option<wgpu::Face> = None;

pub(crate) struct MeshPass {
    pipelines: LitMeshPipelines,
    /// Draws the meshes into a shadow map.
    shadow_pipeline: wgpu::RenderPipeline,
    object_uniforms: DrawUniformPool<ObjectUniform>,
}

impl MeshPass {
    pub(crate) fn new(context: &GpuContext, shared: &SharedBindings) -> Self {
        let device = &context.device;
        let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor { label: Some("mesh shader"), source: world_shader_source!("shaders/mesh.wgsl") });
        let pipeline_layout = shared.pipeline_layout(device, "mesh pipeline layout", &[]);
        let pipelines = LitMeshPipelines::new(context, &LitMeshPipelineDescription { label: "mesh pipeline", layout: &pipeline_layout, shader: &shader, vertex_entry_point: "vertex_main", vertex_buffer_layout: MeshVertex::buffer_layout(), fragment_entry_point: "fragment_main", cull_mode: Some(wgpu::Face::Back) });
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
        Self { pipelines, shadow_pipeline, object_uniforms: DrawUniformPool::new(context, shared, "mesh object uniforms") }
    }

    /// Uploads the draws' uniforms before the render pass begins.
    pub(crate) fn prepare(&mut self, context: &GpuContext, shared: &SharedBindings, draws: &[MeshDraw<'_>]) {
        let uniforms: Vec<ObjectUniform> = draws.iter().map(ObjectUniform::from_draw).collect();
        self.object_uniforms.upload(context, shared, &uniforms);
    }

    /// Issues the solid ones of the draws [`prepare`](Self::prepare) was called with, in the same order; those
    /// `camera_volume` cannot show are left out.
    pub(crate) fn draw(&self, render_pass: &mut wgpu::RenderPass<'_>, shared: &SharedBindings, camera_volume: &ViewVolume, draws: &[MeshDraw<'_>]) {
        let solid = draws.iter().enumerate().filter(|(_, draw)| is_solid(&draw.tint) && camera_volume.may_show(&draw.mesh.bounds, &draw.model_matrix));
        self.draw_stage(render_pass, shared, MeshStage::Solid, solid);
    }

    /// Draws one step of the fading body made of the draws in `body`, out of those [`prepare`](Self::prepare) was called with.
    pub(crate) fn draw_fading(&self, render_pass: &mut wgpu::RenderPass<'_>, shared: &SharedBindings, stage: MeshStage, draws: &[MeshDraw<'_>], body: Range<usize>) {
        self.draw_stage(render_pass, shared, stage, body.clone().zip(&draws[body]));
    }

    /// `draws`: the draws with their numbers among all the frame's.
    fn draw_stage<'draw, 'resources: 'draw>(&self, render_pass: &mut wgpu::RenderPass<'_>, shared: &SharedBindings, stage: MeshStage, draws: impl Iterator<Item = (usize, &'draw MeshDraw<'resources>)>) {
        let mut draws = draws.peekable();
        if draws.peek().is_none() {
            return;
        }
        render_pass.set_pipeline(self.pipelines.of_stage(stage));
        render_pass.set_bind_group(0, &shared.frame_bind_group, &[]);
        for (index, draw) in draws {
            let index_range = draw.index_range.start.min(draw.mesh.index_count())..draw.index_range.end.min(draw.mesh.index_count());
            if index_range.is_empty() {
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
            if index_range.is_empty() || !casts_shadow(&draw.tint) || !light_volume.may_show(&draw.mesh.bounds, &draw.model_matrix) {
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
