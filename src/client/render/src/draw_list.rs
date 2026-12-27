//! What one frame contains. Game code fills a [`DrawList`] with commands and hands it to the
//! [`Renderer`](crate::renderer::Renderer); it never touches pipelines or render passes itself. New kinds of content
//! (terrain patches, skinned characters, interface quads) become new command types here and a new pass behind them.

use std::ops::Range;

use glam::{Mat4, Vec3};

use crate::shadow::ShadowView;
use crate::camera::Camera;
use crate::gpu_context::SurfaceSize;
use crate::grass::{GrassDraw, GrassView};
use crate::interface_pass::InterfaceImage;
use crate::mesh::GpuMesh;
use crate::particle::ParticleDraw;
use crate::renderer::MeshMaterial;
use crate::skinned_mesh::GpuSkinnedMesh;
use crate::skinned_mesh_pass::BoneMatrix;
use crate::sky_box::GpuSkyBox;
use crate::terrain::GpuTerrainPatch;
use crate::tree::{TreeDraw, TreeView};
use crate::water::GpuWaterMesh;

/// How a material treats the texture's alpha channel. The game's opaque textures often keep other data in alpha
/// (a gloss mask on armor), so it is only looked at when the material says so.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub enum AlphaMode {
    #[default]
    Opaque,
    /// Pixels with alpha below the threshold (0..1) are not drawn (leaves, hair, fences).
    Cutout { threshold: f32 },
}

impl AlphaMode {
    /// The threshold the shader compares against; zero never discards.
    pub(crate) fn cutoff(&self) -> f32 {
        match self {
            Self::Opaque => 0.0,
            Self::Cutout { threshold } => *threshold,
        }
    }
}

/// One sun-like light plus the light that reaches every surface regardless of direction.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct DirectionalLight {
    /// From the lit surface toward the light. Its length scales the directional part: the old client hands its
    /// shaders a sun direction that is not of unit length, and the look depends on it.
    pub direction_to_light: Vec3,
    pub color: [f32; 3],
    pub ambient_color: [f32; 3],
}

impl Default for DirectionalLight {
    fn default() -> Self {
        Self { direction_to_light: Vec3::new(0.35, -0.5, 0.8).normalize(), color: [0.75, 0.75, 0.75], ambient_color: [0.45, 0.45, 0.45] }
    }
}

/// How the ground is lit (the old client's terrain shader): brightness = `power` x (`base_intensity` +
/// `diffuse_intensity` x (surface detail normal · `direction_to_light`)). The slope of the ground itself plays no
/// part; only the relief of the textures' normal maps does.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct TerrainLight {
    /// From the ground toward the light, in the normal maps' own axes (z out of the surface); not of unit length.
    pub direction_to_light: Vec3,
    pub base_intensity: f32,
    pub diffuse_intensity: f32,
    pub power: f32,
}

impl Default for TerrainLight {
    /// Ground shown in its textures' own colors, without relief or shadow.
    fn default() -> Self {
        Self { direction_to_light: Vec3::Z, base_intensity: 1.0, diffuse_intensity: 0.0, power: 1.0 }
    }
}

/// Distance fog: the world fades into `color` between the two distances from the camera.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Fog {
    pub color: [f32; 3],
    /// Where the fade starts.
    pub near_distance: f32,
    /// Where nothing but the fog color is left.
    pub far_distance: f32,
}

/// The frame's point of view and surroundings.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct FrameView {
    pub camera: Camera,
    /// The light of the ground, buildings and other rigid meshes.
    pub light: DirectionalLight,
    /// The light of characters (skinned meshes); the old client lights them separately from their surroundings.
    pub character_light: DirectionalLight,
    pub terrain_light: TerrainLight,
    /// Where the frame's shadow maps look from; `None` draws the world without shadows.
    pub shadows: Option<ShadowView>,
    /// RGBA the frame starts with (what shows where neither sky nor world is drawn).
    pub clear_color: [f32; 4],
    pub fog: Option<Fog>,
    /// The wind and the light of trees.
    pub trees: TreeView,
    /// The wind, the light and the trodden place of the grass.
    pub grass: GrassView,
    /// Color of the sun's glint on the glossy parts (texture alpha between 0 and 1) of characters; black for none.
    pub character_highlight_color: [f32; 3],
    /// Time since the scene began; moves what slides with time (the sphere maps of shiny equipment).
    pub elapsed_seconds: f32,
}

impl FrameView {
    /// A view without fog: `clear_color` is the background; characters are lit like everything else.
    pub fn new(camera: Camera, light: DirectionalLight, clear_color: [f32; 4]) -> Self {
        Self { camera, light, character_light: light, terrain_light: TerrainLight::default(), shadows: None, clear_color, fog: None, trees: TreeView::default(), grass: GrassView::default(), character_highlight_color: [0.0; 3], elapsed_seconds: 0.0 }
    }
}

/// Draw a part of a mesh with a material at a place in the world.
pub struct MeshDraw<'resources> {
    pub mesh: &'resources GpuMesh,
    /// The indices to draw, three per triangle.
    pub index_range: Range<u32>,
    pub material: &'resources MeshMaterial,
    /// Model space to world space.
    pub model_matrix: Mat4,
    /// Multiplied with the texture color; white leaves it unchanged. The alpha is one: only
    /// [`DrawList::draw_fading`] makes something see-through.
    pub tint: [f32; 4],
}

impl<'resources> MeshDraw<'resources> {
    pub const UNTINTED: [f32; 4] = [1.0; 4];

    /// The whole mesh, at the place `model_matrix` puts it.
    pub fn whole(mesh: &'resources GpuMesh, material: &'resources MeshMaterial, model_matrix: Mat4) -> Self {
        Self { mesh, index_range: 0..mesh.index_count(), material, model_matrix, tint: Self::UNTINTED }
    }
}

/// Draw a part of a skinned mesh in a pose, with a material, at a place in the world.
pub struct SkinnedMeshDraw<'resources> {
    pub mesh: &'resources GpuSkinnedMesh,
    /// The indices to draw, three per triangle.
    pub index_range: Range<u32>,
    pub material: &'resources MeshMaterial,
    /// The pose: one matrix per bone the mesh's vertices name
    /// ([`SkinnedMeshVertex::bone_indices`](crate::skinned_mesh::SkinnedMeshVertex::bone_indices) are positions in
    /// this slice), each taking bind pose model space to posed model space. Empty draws the bind pose. Draws that
    /// pass the same slice (the material parts of one mesh) share one upload.
    pub bone_matrices: &'resources [BoneMatrix],
    /// Posed model space to world space.
    pub model_matrix: Mat4,
    /// Multiplied with the texture color, as [`MeshDraw::tint`]; white leaves it unchanged.
    pub tint: [f32; 4],
    /// Set for polished equipment: its glossy parts mirror a sphere map.
    pub shine: Option<SurfaceShine>,
    /// The glossy parts of the surface catch the sun's small, sharp glint, polished or not. The old client lets every
    /// character catch it; what the game draws without it is up to the caller.
    pub catches_sun_glint: bool,
}

/// How polished equipment shines (the old client's "specular" materials, `CGrannyMaterial::SetSpecularInfo`): where
/// the texture's alpha is between 0 and 1 the surface mirrors one of the renderer's two sphere maps
/// ([`Renderer::set_sphere_maps`](crate::renderer::Renderer::set_sphere_maps)), the more the higher the alpha.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SurfaceShine {
    /// The item's shininess, 0..1 (larger values count as 1, as in the old client's shader path).
    pub power: f32,
    /// 0: the map of armor, 1: the map of weapons.
    pub sphere_map_index: usize,
}

impl<'resources> SkinnedMeshDraw<'resources> {
    /// The whole mesh in the pose `bone_matrices`, at the place `model_matrix` puts it.
    pub fn whole(mesh: &'resources GpuSkinnedMesh, material: &'resources MeshMaterial, bone_matrices: &'resources [BoneMatrix], model_matrix: Mat4) -> Self {
        Self { mesh, index_range: 0..mesh.index_count(), material, bone_matrices, model_matrix, tint: MeshDraw::UNTINTED, shine: None, catches_sun_glint: true }
    }
}

/// A body less solid than this casts no shadow (`CActorInstance::RenderToShadowMap`).
const SHADOW_OPACITY: f32 = 0.5;

/// Whether a draw with this tint covers what is behind it; the others belong to a [`FadingBody`].
pub(crate) fn is_solid(tint: &[f32; 4]) -> bool {
    tint[3] >= 1.0
}

/// Whether a draw with this tint casts a shadow.
pub(crate) fn casts_shadow(tint: &[f32; 4]) -> bool {
    tint[3] >= SHADOW_OPACITY
}

/// Something see-through as a whole ([`DrawList::draw_fading`]): which draws of the frame it is made of.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct FadingBody {
    pub(crate) meshes: Range<usize>,
    pub(crate) skinned_meshes: Range<usize>,
    /// Where it stands in the world; the farther ones are drawn first.
    place: Vec3,
}

/// Draw a terrain patch with all its texture layers.
pub struct TerrainPatchDraw<'resources> {
    pub patch: &'resources GpuTerrainPatch,
}

/// Draw a water surface.
pub struct WaterDraw<'resources> {
    pub mesh: &'resources GpuWaterMesh,
    /// World position the mesh's vertices are relative to.
    pub origin: Vec3,
    /// The repeating water texture.
    pub material: &'resources MeshMaterial,
    /// Texture coordinates per world unit along X and Y.
    pub texture_scale: [f32; 2],
}

/// Draw text on top of the world, in physical pixels from the top left corner of the surface.
#[derive(Debug, Clone, PartialEq)]
pub struct TextDraw {
    pub text: String,
    /// Top left corner of the first line.
    pub position: [f32; 2],
    /// Font size (height of the em square) in pixels.
    pub size_pixels: f32,
    pub color: [f32; 4],
    /// A one pixel drop shadow in this color, to stay readable over the world.
    pub shadow_color: Option<[f32; 4]>,
}

impl TextDraw {
    pub const WHITE: [f32; 4] = [1.0; 4];
    pub const SHADOW_BLACK: [f32; 4] = [0.0, 0.0, 0.0, 0.85];

    /// White text with a dark shadow.
    pub fn new(text: impl Into<String>, position: [f32; 2], size_pixels: f32) -> Self {
        Self { text: text.into(), position, size_pixels, color: Self::WHITE, shadow_color: Some(Self::SHADOW_BLACK) }
    }

    pub fn with_color(mut self, color: [f32; 4]) -> Self {
        self.color = color;
        self
    }
}

/// A rectangle on the surface, in physical pixels from its top left corner (Y down).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PixelRectangle {
    pub left: f32,
    pub top: f32,
    pub right: f32,
    pub bottom: f32,
}

impl PixelRectangle {
    pub fn from_position_and_size(position: [f32; 2], size: [f32; 2]) -> Self {
        Self { left: position[0], top: position[1], right: position[0] + size[0], bottom: position[1] + size[1] }
    }

    pub fn width(&self) -> f32 {
        self.right - self.left
    }

    pub fn height(&self) -> f32 {
        self.bottom - self.top
    }

    /// The rectangle with every edge moved outward by `distance`.
    pub fn grown(&self, distance: f32) -> Self {
        Self { left: self.left - distance, top: self.top - distance, right: self.right + distance, bottom: self.bottom + distance }
    }

    /// The whole pixels of a surface this rectangle covers, as x, y, width, height; zero wide or high when it lies
    /// outside the surface.
    pub(crate) fn scissor(&self, surface_size: SurfaceSize) -> [u32; 4] {
        let clamped = |value: f32, limit: u32| (value.round().max(0.0) as u32).min(limit);
        let (left, right) = (clamped(self.left, surface_size.width), clamped(self.right, surface_size.width));
        let (top, bottom) = (clamped(self.top, surface_size.height), clamped(self.bottom, surface_size.height));
        [left, top, right.saturating_sub(left), bottom.saturating_sub(top)]
    }
}

/// The picture of an interface quad.
#[derive(Clone)]
pub struct InterfacePicture<'resources> {
    pub image: &'resources InterfaceImage,
    /// The part of the image to show, in its texels; `None` shows all of it.
    pub source: Option<PixelRectangle>,
    /// Makes the picture a frame of nine parts: left, top, right and bottom border widths in texels. The corners
    /// keep their size, the edges stretch along their length, the middle stretches both ways.
    pub frame_insets: Option<[f32; 4]>,
    /// How many surface pixels wide a frame border of one texel is (the interface scale; 1 draws the borders at
    /// the picture's own size).
    pub frame_border_scale: f32,
    /// Uses point sampling to keep enlarged pixel artwork crisp.
    pub nearest: bool,
}

/// One rectangle of the interface: a picture or a plain color.
#[derive(Clone)]
pub struct InterfaceQuad<'resources> {
    pub rectangle: PixelRectangle,
    /// `None` fills the rectangle with `color` alone.
    pub picture: Option<InterfacePicture<'resources>>,
    /// The fill color, or what the picture is multiplied with (RGBA; white leaves it unchanged).
    pub color: [f32; 4],
    /// The color at the lower edge when `color` is only the upper edge's; between them one turns into the other.
    pub lower_color: Option<[f32; 4]>,
    /// Radius of the rounded corners in pixels; zero for square corners.
    pub corner_radius: f32,
    /// Width of the fade across the edge, in pixels. 1 (or less) is a crisp edge; larger values make a plain
    /// rectangle a soft blot, which is how shadows and glows are drawn.
    pub edge_softness: f32,
    /// Turns the rectangle around its middle, clockwise on screen, in radians.
    pub rotation_radians: f32,
    /// Shows only what of the rectangle lies inside this outline, instead of inside its own: how a picture that
    /// moves under a round window (the map of the mini map) is cut to the window's shape.
    pub cut: Option<InterfaceCut>,
}

/// An outline with rounded corners that cuts what is drawn inside it. A radius of half its side makes it a circle.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct InterfaceCut {
    pub rectangle: PixelRectangle,
    pub corner_radius: f32,
}

impl<'resources> InterfaceQuad<'resources> {
    /// A plain rectangle with square corners.
    pub fn colored(rectangle: PixelRectangle, color: [f32; 4]) -> Self {
        Self { rectangle, picture: None, color, lower_color: None, corner_radius: 0.0, edge_softness: 0.0, rotation_radians: 0.0, cut: None }
    }

    /// The whole of `image` stretched over `rectangle`.
    pub fn pictured(rectangle: PixelRectangle, image: &'resources InterfaceImage) -> Self {
        Self { picture: Some(InterfacePicture { image, source: None, frame_insets: None, frame_border_scale: 1.0, nearest: false }), ..Self::colored(rectangle, MeshDraw::UNTINTED) }
    }
}

pub enum InterfaceDrawContent<'resources> {
    Quad(InterfaceQuad<'resources>),
    Text(TextDraw),
}

/// One step of drawing the interface. Steps are drawn in the order they were submitted, each over the ones before.
pub struct InterfaceDraw<'resources> {
    pub content: InterfaceDrawContent<'resources>,
    /// Nothing is drawn outside this rectangle (the inside of a scrolling list, a window being closed).
    pub clip: Option<PixelRectangle>,
}

/// Everything to draw in one frame, in submission order within each kind. Kinds are drawn in this order: sky box,
/// terrain, meshes, trees, skinned meshes, water (see-through, so after everything solid),
/// grass (where the old client has it), what is fading in or out, the particles of effects
/// (blended over the finished world), then the overlay: texts, and the interface on top of them.
#[derive(Default)]
pub struct DrawList<'resources> {
    /// What is behind the world; without one the frame's clear color is.
    pub sky_box: Option<&'resources GpuSkyBox>,
    pub terrain_patches: Vec<TerrainPatchDraw<'resources>>,
    pub meshes: Vec<MeshDraw<'resources>>,
    pub trees: Vec<TreeDraw<'resources>>,
    pub skinned_meshes: Vec<SkinnedMeshDraw<'resources>>,
    /// The meshes and skinned meshes that are see-through, body by body.
    fading_bodies: Vec<FadingBody>,
    pub waters: Vec<WaterDraw<'resources>>,
    pub grass: Vec<GrassDraw<'resources>>,
    pub particles: Vec<ParticleDraw<'resources>>,
    pub texts: Vec<TextDraw>,
    pub interface: Vec<InterfaceDraw<'resources>>,
}

impl<'resources> DrawList<'resources> {
    pub fn new() -> Self {
        Self::default()
    }

    /// Draws `sky_box` behind everything else (a frame has one sky: the last call counts).
    pub fn draw_sky_box(&mut self, sky_box: &'resources GpuSkyBox) {
        self.sky_box = Some(sky_box);
    }

    pub fn draw_mesh(&mut self, draw: MeshDraw<'resources>) {
        debug_assert!(is_solid(&draw.tint), "see-through meshes are drawn with `draw_fading`");
        self.meshes.push(draw);
    }

    pub fn draw_tree(&mut self, draw: TreeDraw<'resources>) {
        self.trees.push(draw);
    }

    pub fn draw_skinned_mesh(&mut self, draw: SkinnedMeshDraw<'resources>) {
        debug_assert!(is_solid(&draw.tint), "see-through meshes are drawn with `draw_fading`");
        self.skinned_meshes.push(draw);
    }

    /// Draws the meshes and skinned meshes `draw` submits as one body that covers what is behind it by `opacity`
    /// (0: not there, 1: solid). The world shows through the body, the body's own inside and far side do not.
    /// `place` is where it stands in the world, for its order among other fading bodies.
    pub fn draw_fading(&mut self, opacity: f32, place: Vec3, draw: impl FnOnce(&mut Self)) {
        if opacity <= 0.0 {
            return;
        }
        let (first_mesh, first_skinned_mesh) = (self.meshes.len(), self.skinned_meshes.len());
        draw(self);
        if opacity >= 1.0 {
            return;
        }
        self.meshes[first_mesh..].iter_mut().for_each(|mesh| mesh.tint[3] = opacity);
        self.skinned_meshes[first_skinned_mesh..].iter_mut().for_each(|mesh| mesh.tint[3] = opacity);
        self.fading_bodies.push(FadingBody { meshes: first_mesh..self.meshes.len(), skinned_meshes: first_skinned_mesh..self.skinned_meshes.len(), place });
    }

    /// The fading bodies in the order they have to be drawn in: the farthest from `eye` first.
    pub(crate) fn fading_bodies_from_behind(&self, eye: Vec3) -> Vec<&FadingBody> {
        let mut bodies: Vec<&FadingBody> = self.fading_bodies.iter().collect();
        bodies.sort_by(|first, second| second.place.distance_squared(eye).total_cmp(&first.place.distance_squared(eye)));
        bodies
    }

    pub fn draw_terrain_patch(&mut self, patch: &'resources GpuTerrainPatch) {
        self.terrain_patches.push(TerrainPatchDraw { patch });
    }

    pub fn draw_water(&mut self, draw: WaterDraw<'resources>) {
        self.waters.push(draw);
    }

    pub fn draw_grass(&mut self, draw: GrassDraw<'resources>) {
        self.grass.push(draw);
    }

    /// Draws the particles of one texture over the world, after the draws submitted before it.
    pub fn draw_particles(&mut self, draw: ParticleDraw<'resources>) {
        self.particles.push(draw);
    }

    pub fn draw_text(&mut self, draw: TextDraw) {
        self.texts.push(draw);
    }

    /// Adds a step to the interface, over everything submitted before it.
    pub fn draw_interface(&mut self, content: InterfaceDrawContent<'resources>, clip: Option<PixelRectangle>) {
        self.interface.push(InterfaceDraw { content, clip });
    }
}

#[cfg(test)]
#[path = "../../../../tests/unit/client/render/draw_list.rs"]
mod tests;
