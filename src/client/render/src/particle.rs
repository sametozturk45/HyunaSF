//! Particles of effects: textured quads that face the camera (or stand, lie or follow their movement), blended over
//! the finished world with the effect's own blend factors. Drawn after the water and before the interface, with the
//! depth test on and depth writes off, as the old client does (`CEffectInstance::OnRender`,
//! `CParticleSystemInstance::OnRender`, `CParticleInstance::Transform` in `EffectLib`).
//!
//! The quads are built on the CPU every frame ([`quad_axes`], [`quad_corners`]: pure) and uploaded into one growing
//! vertex buffer; consecutive draws with the same texture and blend become one GPU draw.

use std::collections::HashMap;
use std::ops::Range;

use glam::{Quat, Vec3};

use crate::camera::CameraPose;
use crate::draw_list::FrameView;
use crate::gpu_context::GpuContext;
use crate::renderer::MeshMaterial;
use crate::shared_bindings::{SharedBindings, depth_state, world_shader_source};

/// A factor of the blend equation `source x source factor + destination x destination factor` (`D3DBLEND_*`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ParticleBlendFactor {
    Zero,
    One,
    SourceColor,
    InverseSourceColor,
    SourceAlpha,
    InverseSourceAlpha,
    DestinationAlpha,
    InverseDestinationAlpha,
    DestinationColor,
    InverseDestinationColor,
    SourceAlphaSaturated,
}

impl ParticleBlendFactor {
    /// The factor a Direct3D 9 `D3DBLEND_*` number names; `None` for numbers Direct3D 9 does not define for a
    /// single factor.
    pub fn from_direct3d(number: u8) -> Option<Self> {
        Some(match number {
            1 => Self::Zero,
            2 => Self::One,
            3 => Self::SourceColor,
            4 => Self::InverseSourceColor,
            5 => Self::SourceAlpha,
            6 => Self::InverseSourceAlpha,
            7 => Self::DestinationAlpha,
            8 => Self::InverseDestinationAlpha,
            9 => Self::DestinationColor,
            10 => Self::InverseDestinationColor,
            11 => Self::SourceAlphaSaturated,
            _ => return None,
        })
    }

    fn gpu_factor(self) -> wgpu::BlendFactor {
        match self {
            Self::Zero => wgpu::BlendFactor::Zero,
            Self::One => wgpu::BlendFactor::One,
            Self::SourceColor => wgpu::BlendFactor::Src,
            Self::InverseSourceColor => wgpu::BlendFactor::OneMinusSrc,
            Self::SourceAlpha => wgpu::BlendFactor::SrcAlpha,
            Self::InverseSourceAlpha => wgpu::BlendFactor::OneMinusSrcAlpha,
            Self::DestinationAlpha => wgpu::BlendFactor::DstAlpha,
            Self::InverseDestinationAlpha => wgpu::BlendFactor::OneMinusDstAlpha,
            Self::DestinationColor => wgpu::BlendFactor::Dst,
            Self::InverseDestinationColor => wgpu::BlendFactor::OneMinusDst,
            Self::SourceAlphaSaturated => wgpu::BlendFactor::SrcAlphaSaturated,
        }
    }
}

/// How a particle is mixed with what is behind it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct ParticleBlend {
    pub source: ParticleBlendFactor,
    pub destination: ParticleBlendFactor,
}

impl ParticleBlend {
    /// Ordinary see-through drawing; also what the old client's effects start from (`CEffectInstance::OnRender`).
    pub const ALPHA: Self = Self { source: ParticleBlendFactor::SourceAlpha, destination: ParticleBlendFactor::InverseSourceAlpha };
    /// Light added to the picture, weighted by alpha: the default of particle scripts.
    pub const ADDITIVE_ALPHA: Self = Self { source: ParticleBlendFactor::SourceAlpha, destination: ParticleBlendFactor::One };
    /// Not blended at all: what is drawn covers what was there.
    pub const OPAQUE: Self = Self { source: ParticleBlendFactor::One, destination: ParticleBlendFactor::Zero };
    /// Light added to the picture as it is.
    pub const ADDITIVE: Self = Self { source: ParticleBlendFactor::One, destination: ParticleBlendFactor::One };

    /// The blend of a particle script's `SrcBlendType` / `DestBlendType` (`D3DBLEND_*` numbers), with the two
    /// replacements `CParticleSystemInstance::OnRender` makes: a source of "inverse destination alpha" counts as
    /// "source alpha" and a destination of "destination alpha" as "one" (the old client's target has no alpha to
    /// read). Numbers Direct3D does not know fall back to the corresponding factor of [`Self::ALPHA`].
    pub fn from_direct3d(source: u8, destination: u8) -> Self {
        let source = match ParticleBlendFactor::from_direct3d(source) {
            Some(ParticleBlendFactor::InverseDestinationAlpha) => ParticleBlendFactor::SourceAlpha,
            Some(factor) => factor,
            None => Self::ALPHA.source,
        };
        let destination = match ParticleBlendFactor::from_direct3d(destination) {
            Some(ParticleBlendFactor::DestinationAlpha) => ParticleBlendFactor::One,
            Some(factor) => factor,
            None => Self::ALPHA.destination,
        };
        Self { source, destination }
    }

    /// Whether the fog has to darken the particle's color itself: only a source factor of "source alpha" lets a
    /// lower alpha alone take the particle out of the picture.
    fn fog_fades_color(self) -> bool {
        self.source != ParticleBlendFactor::SourceAlpha
    }

    fn gpu_blend(self) -> wgpu::BlendState {
        wgpu::BlendState {
            color: wgpu::BlendComponent { src_factor: self.source.gpu_factor(), dst_factor: self.destination.gpu_factor(), operation: wgpu::BlendOperation::Add },
            // The target's own alpha stays as the opaque world left it (a screenshot must not get holes).
            alpha: wgpu::BlendComponent { src_factor: wgpu::BlendFactor::Zero, dst_factor: wgpu::BlendFactor::One, operation: wgpu::BlendOperation::Add },
        }
    }
}

/// How a particle's own color and its texture's color become the drawn color (`D3DTOP_*` of texture stage 0, with
/// the particle color as the first argument and the texture as the second). Alpha is always the product of both.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
#[repr(u32)]
pub enum ParticleColorOperation {
    /// The particle's color alone.
    SelectParticleColor = 2,
    /// The texture alone.
    SelectTexture = 3,
    #[default]
    Modulate = 4,
    ModulateTwice = 5,
    ModulateFourTimes = 6,
    Add = 7,
    AddSigned = 8,
    AddSignedTwice = 9,
    Subtract = 10,
    AddSmooth = 11,
}

impl ParticleColorOperation {
    /// The operation a `D3DTOP_*` number names; the ones that need more than two colors (and "disable") count as
    /// modulate.
    pub fn from_direct3d(number: u8) -> Self {
        match number {
            2 => Self::SelectParticleColor,
            3 => Self::SelectTexture,
            5 => Self::ModulateTwice,
            6 => Self::ModulateFourTimes,
            7 => Self::Add,
            8 => Self::AddSigned,
            9 => Self::AddSignedTwice,
            10 => Self::Subtract,
            11 => Self::AddSmooth,
            _ => Self::Modulate,
        }
    }
}

/// How a particle quad is turned (`BILLBOARD_TYPE_*` of `EffectLib/Type.h`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum ParticleFacing {
    /// Faces the camera whichever way it looks (`BILLBOARD_TYPE_ALL`; the old client draws `BILLBOARD_TYPE_NONE`
    /// the same way).
    #[default]
    Camera,
    /// Stands upright and turns around the vertical toward the camera (`BILLBOARD_TYPE_Y`).
    AroundVertical,
    /// Lies flat on the ground (`BILLBOARD_TYPE_LIE`).
    Lying,
    /// Two upright quads crossing each other at 30 degrees to either side (`BILLBOARD_TYPE_2FACE`).
    TwoFaces,
    /// Three upright quads: one toward the camera and two at 60 degrees to either side (`BILLBOARD_TYPE_3FACE`).
    ThreeFaces,
}

impl ParticleFacing {
    const TWO_FACE_TURNS_DEGREES: [f32; 2] = [-30.0, 30.0];
    const THREE_FACE_TURNS_DEGREES: [f32; 3] = [0.0, -60.0, 60.0];
    const SINGLE_FACE_TURNS_DEGREES: [f32; 1] = [0.0];

    /// The quads one particle is drawn as: the turn of each around the vertical, in degrees
    /// (`NParticleRenderer::TwoSideRenderer` / `ThreeSideRenderer`).
    pub fn face_turns_degrees(self) -> &'static [f32] {
        match self {
            Self::TwoFaces => &Self::TWO_FACE_TURNS_DEGREES,
            Self::ThreeFaces => &Self::THREE_FACE_TURNS_DEGREES,
            Self::Camera | Self::AroundVertical | Self::Lying => &Self::SINGLE_FACE_TURNS_DEGREES,
        }
    }
}

/// One particle: where it is and how it looks, in world space.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ParticleQuad {
    /// The middle of the quad.
    pub position: Vec3,
    /// Half the quad's extent along its two sides. As in the old client the first is the side the texture's V
    /// runs along (up and down on screen for an unturned camera facing quad) and the second the side of U.
    pub half_size: [f32; 2],
    /// Turn in the quad's own plane, in degrees; positive is clockwise on screen for camera facing quads.
    pub rotation_degrees: f32,
    /// Multiplied with the texture (RGBA), see [`ParticleColorOperation`].
    pub color: [f32; 4],
    /// How far the particle moved in its last step; only stretched particles use it (they point along it).
    pub movement: Vec3,
}

/// One corner of a triangle that is drawn like the particles are (an effect mesh, the trail of an arrow), in world space.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct EffectCorner {
    pub position: Vec3,
    pub texture_coordinates: [f32; 2],
}

/// Triangles of an effect that share one color and one opacity.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct EffectTriangles {
    /// Three corners per triangle.
    pub corners: Vec<EffectCorner>,
    /// Multiplied with the texture (RGBA), see [`ParticleColorOperation`].
    pub color: [f32; 4],
}

/// Draw the particles of one texture: one particle system showing one animation frame.
pub struct ParticleDraw<'resources> {
    pub material: &'resources MeshMaterial,
    pub blend: ParticleBlend,
    pub color_operation: ParticleColorOperation,
    pub facing: ParticleFacing,
    /// The quads point along their movement instead of following [`Self::facing`] (`StretchEnable`).
    pub stretched: bool,
    pub quads: Vec<ParticleQuad>,
    /// Drawn with the same texture and blend after the quads, as they are: they do not turn to the camera.
    pub triangles: EffectTriangles,
}

/// The camera's directions as the old client keeps them (`CCamera::SetViewParams`): `cross` is "up x view", which
/// in the right-handed world points to the LEFT of the screen.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct CameraAxes {
    /// From the eye toward the target, unit length.
    pub view: Vec3,
    pub cross: Vec3,
    /// Up on the screen, unit length.
    pub up: Vec3,
}

impl CameraAxes {
    /// A camera looking straight along its up vector has no sideways direction: the world's -X is used.
    pub fn of(pose: &CameraPose) -> Self {
        let view = (pose.target - pose.eye).try_normalize().unwrap_or(Vec3::Y);
        let cross = pose.up.cross(view).try_normalize().unwrap_or(Vec3::NEG_X);
        Self { view, cross, up: view.cross(cross) }
    }
}

/// The two half sides of a particle's quad in world space: `.0` is the direction texture U grows along, `.1` the
/// one V grows along; their lengths are half the quad's extent. Port of `CParticleInstance::Transform`.
/// `face_turn_degrees` is the extra turn around the vertical of one face of a two / three faced particle.
pub fn quad_axes(facing: ParticleFacing, stretched: bool, camera: &CameraAxes, quad: &ParticleQuad, face_turn_degrees: f32) -> (Vec3, Vec3) {
    let rotation_radians = quad.rotation_degrees.to_radians();
    let (mut up, mut cross);
    if stretched {
        // The quad's long side follows the movement, growing only with the logarithm of the speed.
        let length = quad.movement.length();
        up = if length == 0.0 { Vec3::Z } else { quad.movement * ((1.0 + (1.0 + length).ln()) / length) };
        cross = up.cross(camera.view).normalize_or_zero();
    } else {
        match facing {
            ParticleFacing::Lying => {
                let (sine, cosine) = rotation_radians.sin_cos();
                up = Vec3::new(cosine, -sine, 0.0);
                cross = Vec3::new(sine, cosine, 0.0);
            }
            ParticleFacing::AroundVertical | ParticleFacing::TwoFaces | ParticleFacing::ThreeFaces => {
                up = Vec3::Z;
                cross = up.cross(Vec3::new(camera.view.x, camera.view.y, 0.0)).normalize_or_zero();
                if quad.rotation_degrees != 0.0 {
                    // The old client turns by the rotation plus a quarter turn here.
                    let (cosine, sine) = (-rotation_radians.sin(), rotation_radians.cos());
                    (up, cross) = (up * cosine - cross * sine, cross * cosine + up * sine);
                }
            }
            ParticleFacing::Camera => {
                up = -camera.cross;
                cross = camera.up;
                if quad.rotation_degrees != 0.0 {
                    let turn = Quat::from_axis_angle(camera.view, rotation_radians);
                    (up, cross) = (turn * up, turn * cross);
                }
            }
        }
    }
    if face_turn_degrees != 0.0 {
        let turn = Quat::from_rotation_z(face_turn_degrees.to_radians());
        (up, cross) = (turn * up, turn * cross);
    }
    (up * quad.half_size[1], cross * -quad.half_size[0])
}

/// Texture coordinates of a quad's corners, in the order [`quad_corners`] returns them: a triangle strip, as the
/// old client's `m_ParticleMesh`.
pub const QUAD_TEXTURE_COORDINATES: [[f32; 2]; 4] = [[0.0, 1.0], [0.0, 0.0], [1.0, 1.0], [1.0, 0.0]];
/// The corners of the quad's two triangles.
const QUAD_TRIANGLE_CORNERS: [usize; 6] = [0, 1, 2, 2, 1, 3];

/// The four corners of a quad around `position` with the half sides of [`quad_axes`].
pub fn quad_corners(position: Vec3, along_u: Vec3, along_v: Vec3) -> [Vec3; 4] {
    [position - along_u + along_v, position - along_u - along_v, position + along_u + along_v, position + along_u - along_v]
}

/// Bit of [`ParticleVertex::mode`] telling the shader that the fog darkens the color too (see
/// `ParticleBlend::fog_fades_color`); the low bits hold the [`ParticleColorOperation`].
const MODE_FOG_FADES_COLOR: u32 = 1 << 8;

#[repr(C)]
#[derive(Debug, Clone, Copy, PartialEq, bytemuck::Pod, bytemuck::Zeroable)]
pub(crate) struct ParticleVertex {
    position: [f32; 3],
    texture_coordinates: [f32; 2],
    color: [f32; 4],
    mode: u32,
}

impl ParticleVertex {
    const ATTRIBUTES: [wgpu::VertexAttribute; 4] = wgpu::vertex_attr_array![0 => Float32x3, 1 => Float32x2, 2 => Float32x4, 3 => Uint32];
}

/// What the shader has to know about a draw beside its colors ([`ParticleVertex::mode`]).
fn vertex_mode(blend: ParticleBlend, color_operation: ParticleColorOperation) -> u32 {
    color_operation as u32 | if blend.fog_fades_color() { MODE_FOG_FADES_COLOR } else { 0 }
}

/// Appends the triangles of every quad of a draw to `vertices`.
pub(crate) fn append_draw_vertices(vertices: &mut Vec<ParticleVertex>, camera: &CameraAxes, blend: ParticleBlend, color_operation: ParticleColorOperation, facing: ParticleFacing, stretched: bool, quads: &[ParticleQuad]) {
    let mode = vertex_mode(blend, color_operation);
    let face_turns = facing.face_turns_degrees();
    vertices.reserve(quads.len() * face_turns.len() * QUAD_TRIANGLE_CORNERS.len());
    for quad in quads {
        for &face_turn_degrees in face_turns {
            let (along_u, along_v) = quad_axes(facing, stretched, camera, quad, face_turn_degrees);
            let corners = quad_corners(quad.position, along_u, along_v);
            vertices.extend(QUAD_TRIANGLE_CORNERS.iter().map(|&corner| ParticleVertex { position: corners[corner].to_array(), texture_coordinates: QUAD_TEXTURE_COORDINATES[corner], color: quad.color, mode }));
        }
    }
}

/// Appends the triangles of an effect as they are.
pub(crate) fn append_effect_triangles(vertices: &mut Vec<ParticleVertex>, blend: ParticleBlend, color_operation: ParticleColorOperation, triangles: &EffectTriangles) {
    let mode = vertex_mode(blend, color_operation);
    vertices.extend(triangles.corners.iter().map(|corner| ParticleVertex { position: corner.position.to_array(), texture_coordinates: corner.texture_coordinates, color: triangles.color, mode }));
}

/// Consecutive draws that share a texture and a blend: one GPU draw.
struct ParticleBatch {
    blend: ParticleBlend,
    /// The first of the batch's draws; its material is bound.
    draw_index: usize,
    vertices: Range<u32>,
}

pub(crate) struct ParticlePass {
    shader: wgpu::ShaderModule,
    pipeline_layout: wgpu::PipelineLayout,
    /// One pipeline per blend an effect asked for so far; the blend is part of a pipeline.
    pipelines: HashMap<ParticleBlend, wgpu::RenderPipeline>,
    vertex_buffer: wgpu::Buffer,
    vertex_capacity: usize,
    batches: Vec<ParticleBatch>,
}

impl ParticlePass {
    const INITIAL_VERTEX_CAPACITY: usize = 1024;

    pub(crate) fn new(context: &GpuContext, shared: &SharedBindings) -> Self {
        let device = &context.device;
        let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor { label: Some("particle shader"), source: world_shader_source!("shaders/particle.wgsl") });
        // Particles need no per-draw uniform: the frame, then the texture.
        let pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor { label: Some("particle pipeline layout"), bind_group_layouts: &[Some(&shared.frame_layout), Some(&shared.material_layout)], immediate_size: 0 });
        Self { shader, pipeline_layout, pipelines: HashMap::new(), vertex_buffer: Self::create_vertex_buffer(device, Self::INITIAL_VERTEX_CAPACITY), vertex_capacity: Self::INITIAL_VERTEX_CAPACITY, batches: Vec::new() }
    }

    fn create_vertex_buffer(device: &wgpu::Device, vertex_capacity: usize) -> wgpu::Buffer {
        device.create_buffer(&wgpu::BufferDescriptor { label: Some("particle vertices"), size: (vertex_capacity * size_of::<ParticleVertex>()) as wgpu::BufferAddress, usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST, mapped_at_creation: false })
    }

    fn create_pipeline(&self, context: &GpuContext, blend: ParticleBlend) -> wgpu::RenderPipeline {
        context.device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("particle pipeline"),
            layout: Some(&self.pipeline_layout),
            vertex: wgpu::VertexState {
                module: &self.shader,
                entry_point: Some("vertex_main"),
                compilation_options: Default::default(),
                buffers: &[Some(wgpu::VertexBufferLayout { array_stride: size_of::<ParticleVertex>() as wgpu::BufferAddress, step_mode: wgpu::VertexStepMode::Vertex, attributes: &ParticleVertex::ATTRIBUTES })],
            },
            // Seen from both sides, hidden by what is in front, never hiding what is drawn after (the old client:
            // no culling, depth writes off).
            primitive: wgpu::PrimitiveState { cull_mode: None, ..Default::default() },
            depth_stencil: Some(depth_state(false, wgpu::CompareFunction::LessEqual)),
            multisample: wgpu::MultisampleState::default(),
            fragment: Some(wgpu::FragmentState {
                module: &self.shader,
                entry_point: Some("fragment_main"),
                compilation_options: Default::default(),
                targets: &[Some(wgpu::ColorTargetState { format: context.color_format(), blend: Some(blend.gpu_blend()), write_mask: wgpu::ColorWrites::ALL })],
            }),
            multiview_mask: None,
            cache: None,
        })
    }

    /// Builds the frame's quads for the frame's camera and uploads them.
    pub(crate) fn prepare(&mut self, context: &GpuContext, view: &FrameView, draws: &[ParticleDraw<'_>]) {
        self.batches.clear();
        let camera = CameraAxes::of(&view.camera.pose);
        let mut vertices: Vec<ParticleVertex> = Vec::new();
        for (draw_index, draw) in draws.iter().enumerate() {
            let first_vertex = vertices.len() as u32;
            append_draw_vertices(&mut vertices, &camera, draw.blend, draw.color_operation, draw.facing, draw.stretched, &draw.quads);
            append_effect_triangles(&mut vertices, draw.blend, draw.color_operation, &draw.triangles);
            let end_vertex = vertices.len() as u32;
            if end_vertex == first_vertex {
                continue;
            }
            match self.batches.last_mut() {
                Some(batch) if batch.blend == draw.blend && draws[batch.draw_index].material.bind_group == draw.material.bind_group => batch.vertices.end = end_vertex,
                _ => self.batches.push(ParticleBatch { blend: draw.blend, draw_index, vertices: first_vertex..end_vertex }),
            }
        }
        for batch_index in 0..self.batches.len() {
            let blend = self.batches[batch_index].blend;
            if !self.pipelines.contains_key(&blend) {
                let pipeline = self.create_pipeline(context, blend);
                self.pipelines.insert(blend, pipeline);
            }
        }
        if vertices.is_empty() {
            return;
        }
        if vertices.len() > self.vertex_capacity {
            self.vertex_capacity = vertices.len().next_power_of_two();
            self.vertex_buffer = Self::create_vertex_buffer(&context.device, self.vertex_capacity);
        }
        context.queue.write_buffer(&self.vertex_buffer, 0, bytemuck::cast_slice(&vertices));
    }

    pub(crate) fn draw(&self, render_pass: &mut wgpu::RenderPass<'_>, shared: &SharedBindings, draws: &[ParticleDraw<'_>]) {
        if self.batches.is_empty() {
            return;
        }
        render_pass.set_bind_group(0, &shared.frame_bind_group, &[]);
        render_pass.set_vertex_buffer(0, self.vertex_buffer.slice(..));
        for batch in &self.batches {
            let Some(pipeline) = self.pipelines.get(&batch.blend) else { continue };
            render_pass.set_pipeline(pipeline);
            render_pass.set_bind_group(1, &draws[batch.draw_index].material.bind_group, &[]);
            render_pass.draw(batch.vertices.clone(), 0..1);
        }
    }
}

#[cfg(test)]
#[path = "../../../../tests/unit/client/render/particle.rs"]
mod tests;
