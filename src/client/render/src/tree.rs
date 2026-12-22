//! Trees: bark, fronds and camera facing leaf cards, swaying in the wind, drawn once per place a tree stands
//! (instanced). The geometry comes in as plain vertices; how a tree is grown from its file is not known here.
//!
//! The old client draws its trees apart from everything else (`SpeedTreeLib/SpeedTreeForestDirectX8.cpp`): only
//! moved to their place, never turned or scaled, both sides of every triangle, with an alpha test, and always at
//! their most detailed level (`SetLodLevel(1.0f)`). This pass does the same.

use std::ops::Range;

use glam::{Mat4, Vec2, Vec3};
use wgpu::util::DeviceExt;

use crate::camera::CameraPose;
use crate::draw_list::FrameView;
use crate::gpu_context::GpuContext;
use crate::mesh::GpuMesh;
use crate::mesh_pass::SHADOW_CULL_MODE;
use crate::renderer::MeshMaterial;
use crate::shadow_maps::DepthPipelineDescription;
use crate::shared_bindings::{DrawUniformPool, SharedBindings, depth_state, world_shader_source};
use crate::visibility::{BoundingBox, ViewVolume};

/// How many wind matrices the trees of a frame share (`c_nNumWindMatrices`); a vertex names one of them.
pub const WIND_MATRIX_COUNT: usize = 4;
/// The alpha reference the old client draws trees with at their most detailed level (`c_nDefaultAlphaTestValue`
/// of 255): pixels whose alpha is not above it are left out.
pub const TREE_ALPHA_REFERENCE: f32 = 84.0 / 255.0;

/// The largest angle (degrees) a branch is thrown per unit of wind strength (`fBaseAngle`).
const WIND_ANGLE_PER_STRENGTH_DEGREES: f32 = 12.5;
/// How fast each wind matrix swings around X and around Y (`afFrequencies`), times [`WIND_BASE_FREQUENCY`].
const WIND_FREQUENCIES: [[f32; 2]; WIND_MATRIX_COUNT] = [[0.12, 0.52], [0.06, 0.20], [0.10, 0.15], [0.27, 0.40]];
const WIND_BASE_FREQUENCY: f32 = 0.01;
/// The old client advances its wind clock by 1.1 every drawn frame, whatever the frame takes; this is that clock at
/// sixty frames a second, so that the trees sway equally fast at any frame rate.
const WIND_CLOCK_UNITS_PER_SECOND: f32 = 1.1 * 60.0;

/// What the wind does to a fully swaying tree vertex at a moment: a small turn around X, then around Y, around the
/// foot of the tree (`CSpeedTreeForest::SetupWindMatrices`). No wind gives identities.
pub fn wind_matrices(wind_strength: f32, elapsed_seconds: f32) -> [Mat4; WIND_MATRIX_COUNT] {
    let clock = elapsed_seconds * WIND_CLOCK_UNITS_PER_SECOND;
    let largest_angle = (wind_strength * WIND_ANGLE_PER_STRENGTH_DEGREES).to_radians();
    WIND_FREQUENCIES.map(|[frequency_x, frequency_y]| {
        let (sine_x, cosine_x) = (largest_angle * (WIND_BASE_FREQUENCY * frequency_x * clock).sin()).sin_cos();
        let (sine_y, cosine_y) = (largest_angle * (WIND_BASE_FREQUENCY * frequency_y * clock).cos()).sin_cos();
        // The client's rows, written here as the columns glam wants.
        Mat4::from_cols_array_2d(&[[cosine_y, sine_x * sine_y, sine_y * cosine_x, 0.0], [0.0, cosine_x, -sine_x, 0.0], [-sine_y, sine_x * cosine_y, cosine_x * cosine_y, 0.0], [0.0, 0.0, 0.0, 1.0]])
    })
}

/// The frame's wind and the light of trees. Bark and foliage are lit by different formulas with different lights;
/// both use the frame's sun direction.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct TreeView {
    pub wind_matrices: [Mat4; WIND_MATRIX_COUNT],
    /// Bark: `ambient + light x (tilted normal · sun)`, squared, times the texture.
    pub bark_light_color: [f32; 3],
    pub bark_ambient_color: [f32; 3],
    /// Fronds and leaves: `light x tree material diffuse x (normal · sun) + ambient x tree material ambient`.
    pub foliage_light_color: [f32; 3],
    pub foliage_ambient_color: [f32; 3],
}

impl Default for TreeView {
    /// Still air; trees shown in their textures' own colors.
    fn default() -> Self {
        Self { wind_matrices: [Mat4::IDENTITY; WIND_MATRIX_COUNT], bark_light_color: [0.0; 3], bark_ambient_color: [1.0; 3], foliage_light_color: [0.0; 3], foliage_ambient_color: [1.0; 3] }
    }
}

/// One corner of a tree triangle.
#[repr(C)]
#[derive(Debug, Clone, Copy, PartialEq, bytemuck::Pod, bytemuck::Zeroable)]
pub struct TreeVertex {
    /// Relative to the foot of the tree. For a leaf card: the point the card hangs on, the same for its four corners.
    pub position: [f32; 3],
    pub normal: [f32; 3],
    /// (U, V) with V = 0 at the top row of the texture.
    pub texture_coordinates: [f32; 2],
    /// Which wind matrix moves the vertex (0 ..< [`WIND_MATRIX_COUNT`]) and how much of it (0 stands still).
    pub wind: [f32; 2],
    /// Leaf cards only: where the corner is from `position`, along the camera's right and up vectors. Zero for
    /// bark and fronds.
    pub card_offset: [f32; 2],
}

impl TreeVertex {
    /// The farthest from the foot of the tree `tree_world_position` (`shaders/tree_common.wgsl`) can put the vertex:
    /// the wind turns it around the foot and moves it part of the way there; a leaf's corner is then spread around it.
    fn reach(&self) -> f32 {
        let [_, wind_share] = self.wind;
        Vec3::from(self.position).length() * ((1.0 - wind_share).abs() + wind_share.abs()) + Vec2::from(self.card_offset).length()
    }

    const ATTRIBUTES: [wgpu::VertexAttribute; 5] = wgpu::vertex_attr_array![0 => Float32x3, 1 => Float32x3, 2 => Float32x2, 3 => Float32x2, 4 => Float32x2];

    fn buffer_layout() -> wgpu::VertexBufferLayout<'static> {
        wgpu::VertexBufferLayout { array_stride: size_of::<Self>() as wgpu::BufferAddress, step_mode: wgpu::VertexStepMode::Vertex, attributes: &Self::ATTRIBUTES }
    }
}

/// The triangles of one kind of tree; its bark, fronds and leaves are index ranges of it.
pub struct GpuTreeMesh {
    mesh: GpuMesh,
    /// How far from its foot the tree reaches in any direction, however the wind bends it and its leaves turn.
    reach: f32,
    memory_bytes: u64,
}

impl GpuTreeMesh {
    pub fn new(device: &wgpu::Device, label: &str, vertices: &[TreeVertex], indices: &[u32]) -> Self {
        let bounds = BoundingBox::around(vertices.iter().map(|vertex| Vec3::from(vertex.position)));
        Self { mesh: GpuMesh::from_vertices(device, label, vertices, indices, bounds), reach: vertices.iter().map(TreeVertex::reach).fold(0.0, f32::max), memory_bytes: (size_of_val(vertices) + size_of_val(indices)) as u64 }
    }

    pub fn index_count(&self) -> u32 {
        self.mesh.index_count()
    }

    pub fn memory_bytes(&self) -> u64 {
        self.memory_bytes
    }
}

/// The places trees of one kind stand at: one world position (of the tree's foot) per tree.
pub struct GpuTreeInstances {
    buffer: wgpu::Buffer,
    count: u32,
    /// Around the feet of the trees.
    bounds: BoundingBox,
}

impl GpuTreeInstances {
    const ATTRIBUTES: [wgpu::VertexAttribute; 1] = wgpu::vertex_attr_array![5 => Float32x3];

    pub fn new(device: &wgpu::Device, label: &str, positions: &[Vec3]) -> Self {
        let bounds = BoundingBox::around(positions.iter().copied());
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

/// Which of the old client's two ways of lighting a part of a tree is drawn with.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TreeSurface {
    /// Trunk and branches: lit per pixel, darkened by the shadow maps.
    Bark,
    /// Fronds and leaves: lit per vertex, never in shadow.
    Foliage,
}

/// Draw a part of a tree mesh at every place of `instances`.
pub struct TreeDraw<'resources> {
    pub mesh: &'resources GpuTreeMesh,
    /// The indices to draw, three per triangle.
    pub index_range: Range<u32>,
    /// The part's texture. Its alpha mode is not looked at: trees are always cut out at `alpha_reference`.
    pub material: &'resources MeshMaterial,
    pub instances: &'resources GpuTreeInstances,
    pub surface: TreeSurface,
    /// The tree's own material, for [`TreeSurface::Foliage`].
    pub material_diffuse: [f32; 3],
    pub material_ambient: [f32; 3],
    /// Pixels whose alpha is not above this (0..1) are left out, in the frame and in the shadow maps.
    pub alpha_reference: f32,
}

/// Mirrors `TreeDrawUniform` in `shaders/tree_common.wgsl`.
#[repr(C)]
#[derive(Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
struct TreeDrawUniform {
    material_diffuse: [f32; 4],
    material_ambient: [f32; 4],
    parameters: [f32; 4],
}

impl TreeDrawUniform {
    fn from_draw(draw: &TreeDraw<'_>) -> Self {
        let extended = |color: [f32; 3]| [color[0], color[1], color[2], 1.0];
        let surface = match draw.surface {
            TreeSurface::Bark => 0.0,
            TreeSurface::Foliage => 1.0,
        };
        Self { material_diffuse: extended(draw.material_diffuse), material_ambient: extended(draw.material_ambient), parameters: [draw.alpha_reference, surface, 0.0, 0.0] }
    }
}

/// Mirrors `TreeFrameUniform` in `shaders/tree_common.wgsl`.
#[repr(C)]
#[derive(Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
struct TreeFrameUniform {
    wind_matrices: [[[f32; 4]; 4]; WIND_MATRIX_COUNT],
    camera_right: [f32; 4],
    camera_up: [f32; 4],
    bark_light_color: [f32; 4],
    bark_ambient_color: [f32; 4],
    foliage_light_color: [f32; 4],
    foliage_ambient_color: [f32; 4],
}

/// The unit vectors pointing right and up on the screen of a camera in `pose`; leaf cards are spread along them.
/// A camera looking straight along its up vector has no "right": the world's X is used.
pub fn camera_right_and_up(pose: &CameraPose) -> (Vec3, Vec3) {
    let forward = (pose.target - pose.eye).normalize_or_zero();
    let right = forward.cross(pose.up).try_normalize().unwrap_or(Vec3::X);
    (right, right.cross(forward).try_normalize().unwrap_or(pose.up))
}

impl TreeFrameUniform {
    fn from_view(view: &FrameView) -> Self {
        let extended = |color: [f32; 3]| [color[0], color[1], color[2], 1.0];
        let (camera_right, camera_up) = camera_right_and_up(&view.camera.pose);
        Self {
            wind_matrices: view.trees.wind_matrices.map(|matrix| matrix.to_cols_array_2d()),
            camera_right: camera_right.extend(0.0).to_array(),
            camera_up: camera_up.extend(0.0).to_array(),
            bark_light_color: extended(view.trees.bark_light_color),
            bark_ambient_color: extended(view.trees.bark_ambient_color),
            foliage_light_color: extended(view.trees.foliage_light_color),
            foliage_ambient_color: extended(view.trees.foliage_ambient_color),
        }
    }
}

pub(crate) struct TreePass {
    pipeline: wgpu::RenderPipeline,
    /// Draws the trees into a shadow map, cut out by their textures.
    shadow_pipeline: wgpu::RenderPipeline,
    draw_uniforms: DrawUniformPool<TreeDrawUniform>,
    frame_uniform_buffer: wgpu::Buffer,
    /// Group 3 of both pipelines: the wind, the camera's axes and the light of trees.
    frame_bind_group: wgpu::BindGroup,
}

impl TreePass {
    pub(crate) fn new(context: &GpuContext, shared: &SharedBindings) -> Self {
        let device = &context.device;
        let frame_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("tree frame layout"),
            entries: &[wgpu::BindGroupLayoutEntry { binding: 0, visibility: wgpu::ShaderStages::VERTEX | wgpu::ShaderStages::FRAGMENT, ty: wgpu::BindingType::Buffer { ty: wgpu::BufferBindingType::Uniform, has_dynamic_offset: false, min_binding_size: None }, count: None }],
        });
        let frame_uniform_buffer = device.create_buffer(&wgpu::BufferDescriptor { label: Some("tree frame uniform"), size: size_of::<TreeFrameUniform>() as wgpu::BufferAddress, usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST, mapped_at_creation: false });
        let frame_bind_group = device.create_bind_group(&wgpu::BindGroupDescriptor { label: Some("tree frame bind group"), layout: &frame_layout, entries: &[wgpu::BindGroupEntry { binding: 0, resource: frame_uniform_buffer.as_entire_binding() }] });

        let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor { label: Some("tree shader"), source: world_shader_source!("shaders/tree_common.wgsl", "shaders/tree.wgsl") });
        let pipeline_layout = shared.pipeline_layout(device, "tree pipeline layout", &[&frame_layout]);
        let vertex_buffer_layouts = [TreeVertex::buffer_layout(), GpuTreeInstances::buffer_layout()];
        let pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("tree pipeline"),
            layout: Some(&pipeline_layout),
            vertex: wgpu::VertexState { module: &shader, entry_point: Some("vertex_main"), compilation_options: Default::default(), buffers: &vertex_buffer_layouts.clone().map(Some) },
            // Both sides: fronds and leaf cards are single sheets (the old client draws trees with `D3DCULL_NONE`).
            primitive: wgpu::PrimitiveState { front_face: wgpu::FrontFace::Ccw, cull_mode: None, ..Default::default() },
            depth_stencil: Some(depth_state(true, wgpu::CompareFunction::Less)),
            multisample: wgpu::MultisampleState::default(),
            fragment: Some(wgpu::FragmentState { module: &shader, entry_point: Some("fragment_main"), compilation_options: Default::default(), targets: &[Some(wgpu::ColorTargetState { format: context.color_format(), blend: None, write_mask: wgpu::ColorWrites::ALL })] }),
            multiview_mask: None,
            cache: None,
        });
        let shadow_pipeline = shared.shadow_maps.create_depth_pipeline(
            device,
            DepthPipelineDescription {
                label: "tree shadow pipeline",
                shader_source: concat!(include_str!("shaders/tree_common.wgsl"), include_str!("shaders/shadow_tree.wgsl")),
                vertex_entry_point: "vertex_main",
                vertex_buffer_layouts: &vertex_buffer_layouts,
                fragment_entry_point: Some("fragment_main"),
                geometry_layouts: &[DrawUniformPool::<TreeDrawUniform>::layout(shared), &shared.material_layout, &frame_layout],
                cull_mode: SHADOW_CULL_MODE,
            },
        );
        Self { pipeline, shadow_pipeline, draw_uniforms: DrawUniformPool::new(context, shared, "tree draw uniforms"), frame_uniform_buffer, frame_bind_group }
    }

    /// Uploads the frame's wind and tree light and the draws' uniforms before the render passes begin.
    pub(crate) fn prepare(&mut self, context: &GpuContext, shared: &SharedBindings, view: &FrameView, draws: &[TreeDraw<'_>]) {
        if draws.is_empty() {
            return;
        }
        context.queue.write_buffer(&self.frame_uniform_buffer, 0, bytemuck::bytes_of(&TreeFrameUniform::from_view(view)));
        let uniforms: Vec<TreeDrawUniform> = draws.iter().map(TreeDrawUniform::from_draw).collect();
        self.draw_uniforms.upload(context, shared, &uniforms);
    }

    /// Issues the draws [`prepare`](Self::prepare) was called with, in the same order; groups of trees `camera_volume`
    /// cannot show are left out.
    pub(crate) fn draw(&self, render_pass: &mut wgpu::RenderPass<'_>, shared: &SharedBindings, camera_volume: &ViewVolume, draws: &[TreeDraw<'_>]) {
        self.draw_with(render_pass, &self.pipeline, &shared.frame_bind_group, camera_volume, draws);
    }

    /// Draws the same trees into a shadow map, as seen from the light in `light_bind_group`; groups
    /// outside the map's `light_volume` are left out.
    pub(crate) fn draw_shadow(&self, render_pass: &mut wgpu::RenderPass<'_>, light_bind_group: &wgpu::BindGroup, light_volume: &ViewVolume, draws: &[TreeDraw<'_>]) {
        self.draw_with(render_pass, &self.shadow_pipeline, light_bind_group, light_volume, draws);
    }

    /// The frame and the shadow pipelines differ only in their group 0 (the frame, or a shadow map's light).
    fn draw_with(&self, render_pass: &mut wgpu::RenderPass<'_>, pipeline: &wgpu::RenderPipeline, first_bind_group: &wgpu::BindGroup, volume: &ViewVolume, draws: &[TreeDraw<'_>]) {
        if draws.is_empty() {
            return;
        }
        render_pass.set_pipeline(pipeline);
        render_pass.set_bind_group(0, first_bind_group, &[]);
        render_pass.set_bind_group(3, &self.frame_bind_group, &[]);
        for (index, draw) in draws.iter().enumerate() {
            let index_range = draw.index_range.start.min(draw.mesh.index_count())..draw.index_range.end.min(draw.mesh.index_count());
            if index_range.is_empty() || draw.instances.count == 0 || !volume.may_show(&draw.instances.bounds.grown_by(draw.mesh.reach), &Mat4::IDENTITY) {
                continue;
            }
            self.draw_uniforms.bind(render_pass, index);
            render_pass.set_bind_group(2, &draw.material.bind_group, &[]);
            render_pass.set_vertex_buffer(0, draw.mesh.mesh.vertex_buffer.slice(..));
            render_pass.set_vertex_buffer(1, draw.instances.buffer.slice(..));
            render_pass.set_index_buffer(draw.mesh.mesh.index_buffer.slice(..), wgpu::IndexFormat::Uint32);
            render_pass.draw_indexed(index_range, 0, 0..draw.instances.count);
        }
    }
}

#[cfg(test)]
#[path = "../../../../tests/unit/client/render/tree.rs"]
mod tests;
