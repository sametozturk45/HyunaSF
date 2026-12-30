//! The renderer: owns the passes and turns a [`DrawList`] into one presented frame.
//!
//! A frame is one render pass over the target and the depth buffer. Each internal pass first *prepares* (uploads
//! uniforms, vertices, atlas changes) and then *draws* inside the shared render pass, in this order: sky box, terrain,
//! meshes, trees, skinned meshes, water, grass, fading bodies, particles, and the interface overlay (texts, then pictures and windows) on top.

use crate::draw_list::{AlphaMode, DrawList, FrameView};
use crate::gpu_context::{FrameAcquisition, GpuContext, SurfaceSize};
use crate::grass::GrassPass;
use crate::mesh_pass::{MeshPass, MeshStage};
use crate::particle::ParticlePass;
use crate::resource_factory::WorldResourceFactory;
use crate::shadow_maps::ShadowCascade;
use crate::shared_bindings::SharedBindings;
use crate::skinned_mesh_pass::SkinnedMeshPass;
use crate::sky_box::{GpuSkyBox, SkyBoxDescription, SkyBoxPass};
use crate::tree::TreePass;
use crate::terrain::TerrainPass;
use crate::visibility::ViewVolume;
use crate::water::WaterPass;
use crate::text::font_face::FontFace;
use crate::text::glyph_atlas::{GlyphRasterizer, LineMetrics, RasterizedGlyph};
use crate::interface_pass::{InterfaceImage, InterfacePass};
use crate::texture::GpuTexture;

/// A texture as the world passes bind it, with the way its alpha channel is used. Cloning shares the GPU objects.
#[derive(Clone)]
pub struct MeshMaterial {
    pub(crate) bind_group: wgpu::BindGroup,
    pub alpha_mode: AlphaMode,
}

/// What happened to a frame.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FrameOutcome {
    Presented,
    /// The target had nothing to draw into (minimized, resized this instant); nothing was drawn.
    Skipped,
}

/// A picture the renderer draws and the interface shows.
pub struct PictureTarget {
    texture: GpuTexture,
    depth_view: wgpu::TextureView,
    image: InterfaceImage,
    size: SurfaceSize,
}

impl PictureTarget {
    pub fn image(&self) -> &InterfaceImage {
        &self.image
    }

    pub fn size(&self) -> SurfaceSize {
        self.size
    }
}

pub struct Renderer {
    factory: WorldResourceFactory,
    shared: SharedBindings,
    sky_box_pass: SkyBoxPass,
    terrain_pass: TerrainPass,
    mesh_pass: MeshPass,
    tree_pass: TreePass,
    skinned_mesh_pass: SkinnedMeshPass,
    water_pass: WaterPass,
    grass_pass: GrassPass,
    particle_pass: ParticlePass,
    interface_pass: InterfacePass,
    font: Option<FontFace>,
}

/// Stands in for the font of a renderer that has none: no character has ink.
struct NoGlyphs;

impl GlyphRasterizer for NoGlyphs {
    fn rasterize(&self, _character: char, _size_pixels: f32) -> RasterizedGlyph {
        RasterizedGlyph::default()
    }

    fn line_metrics(&self, size_pixels: f32) -> LineMetrics {
        LineMetrics { ascent: size_pixels, line_height: size_pixels }
    }
}

impl std::ops::Deref for Renderer {
    type Target = WorldResourceFactory;

    fn deref(&self) -> &WorldResourceFactory {
        &self.factory
    }
}

impl Renderer {
    /// A renderer without a font: meshes are drawn, text draws are ignored.
    pub fn new(context: &GpuContext) -> Self {
        let shared = SharedBindings::new(context);
        let terrain_pass = TerrainPass::new(context, &shared);
        Self {
            factory: WorldResourceFactory { material_layout: shared.material_layout.clone(), repeating_sampler: shared.repeating_sampler.clone(), terrain_patches: terrain_pass.patch_factory().clone() },
            sky_box_pass: SkyBoxPass::new(context, &shared),
            terrain_pass,
            mesh_pass: MeshPass::new(context, &shared),
            tree_pass: TreePass::new(context, &shared),
            skinned_mesh_pass: SkinnedMeshPass::new(context, &shared),
            water_pass: WaterPass::new(context, &shared),
            grass_pass: GrassPass::new(context, &shared),
            particle_pass: ParticlePass::new(context, &shared),
            interface_pass: InterfacePass::new(context),
            font: None,
            shared,
        }
    }

    /// A renderer whose overlay texts are drawn with `font`.
    pub fn with_font(context: &GpuContext, font: FontFace) -> Self {
        Self { font: Some(font), ..Self::new(context) }
    }

    /// Sets what polished equipment mirrors: the sphere map of armor and the one of weapons. Until this is called
    /// nothing is mirrored.
    pub fn set_sphere_maps(&mut self, context: &GpuContext, armor_sphere_map: &GpuTexture, weapon_sphere_map: &GpuTexture) {
        self.skinned_mesh_pass.set_sphere_maps(context, [armor_sphere_map, weapon_sphere_map]);
    }

    /// Makes a sky box of its face pictures.
    pub fn create_sky_box(&self, context: &GpuContext, description: &SkyBoxDescription<'_>) -> GpuSkyBox {
        self.sky_box_pass.create_sky_box(context, description)
    }

    /// Makes `texture` drawable by interface quads.
    pub fn create_interface_image(&self, context: &GpuContext, texture: &GpuTexture) -> InterfaceImage {
        self.interface_pass.create_image(context, texture)
    }

    pub fn font(&self) -> Option<&FontFace> {
        self.font.as_ref()
    }

    /// Width and height `text` takes at `size_pixels`, for aligning it before drawing (zero without a font).
    pub fn measure_text(&mut self, text: &str, size_pixels: f32) -> [f32; 2] {
        match &self.font {
            Some(font) => self.interface_pass.measure(font, text, size_pixels),
            None => [0.0, 0.0],
        }
    }

    /// Makes a picture of `size` that [`Self::render_picture`] draws into.
    pub fn create_picture_target(&self, context: &GpuContext, size: SurfaceSize) -> PictureTarget {
        let (texture, depth_view) = context.create_picture_textures(size);
        PictureTarget { image: self.create_interface_image(context, &texture), texture, depth_view, size }
    }

    /// Draws a scene of its own into `target`, for the interface to show. Where nothing is drawn the picture keeps the
    /// view's clear color; an alpha of zero lets what lies behind the picture show through.
    pub fn render_picture(&mut self, context: &GpuContext, target: &PictureTarget, view: &FrameView, draw_list: &DrawList<'_>) {
        self.draw_into(context, &target.texture.view, &target.depth_view, view, draw_list);
    }

    /// Draws one frame into the context's target (and shows it, when the target is a window).
    pub fn render(&mut self, context: &mut GpuContext, view: &FrameView, draw_list: &DrawList<'_>) -> FrameOutcome {
        let FrameAcquisition::Ready(frame) = context.acquire_frame() else { return FrameOutcome::Skipped };
        self.draw_into(context, frame.color_view(), context.depth_view(), view, draw_list);
        context.finish_frame(frame);
        FrameOutcome::Presented
    }

    /// Prepares every pass and draws them all into the given views, which are of the context's color and depth format.
    fn draw_into(&mut self, context: &GpuContext, color_view: &wgpu::TextureView, depth_view: &wgpu::TextureView, view: &FrameView, draw_list: &DrawList<'_>) {
        self.shared.prepare(context, view);
        self.terrain_pass.prepare(context, &self.shared, &draw_list.terrain_patches);
        self.mesh_pass.prepare(context, &self.shared, &draw_list.meshes);
        self.tree_pass.prepare(context, &self.shared, view, &draw_list.trees);
        self.skinned_mesh_pass.prepare(context, &self.shared, &draw_list.skinned_meshes);
        self.water_pass.prepare(context, &self.shared, &draw_list.waters);
        self.grass_pass.prepare(context, view, &draw_list.grass);
        self.particle_pass.prepare(context, view, &draw_list.particles);
        // Without a font no character has ink: texts draw nothing, pictures and plain rectangles still do.
        match &self.font {
            Some(font) => self.interface_pass.prepare(context, font, &draw_list.texts, &draw_list.interface),
            None => self.interface_pass.prepare(context, &NoGlyphs, &draw_list.texts, &draw_list.interface),
        }

        let mut encoder = context.device.create_command_encoder(&wgpu::CommandEncoderDescriptor { label: Some("frame") });
        // Everything solid is first drawn from the sun's side into the shadow maps the lit passes read.
        if let Some(shadows) = &view.shadows {
            for cascade in ShadowCascade::ALL {
                let light_volume = ViewVolume::of(cascade.view_projection(shadows));
                let mut shadow_pass = self.shared.shadow_maps.begin_pass(&mut encoder, cascade);
                let light_bind_group = self.shared.shadow_maps.light_bind_group(cascade);
                self.terrain_pass.draw_shadow(&mut shadow_pass, light_bind_group, &draw_list.terrain_patches);
                self.mesh_pass.draw_shadow(&mut shadow_pass, light_bind_group, &light_volume, &draw_list.meshes);
                self.tree_pass.draw_shadow(&mut shadow_pass, light_bind_group, &light_volume, &draw_list.trees);
                self.skinned_mesh_pass.draw_shadow(&mut shadow_pass, light_bind_group, &draw_list.skinned_meshes);
            }
        }
        {
            let camera_volume = ViewVolume::of(view.camera.view_projection_matrix());
            let [red, green, blue, alpha] = view.clear_color.map(f64::from);
            let mut render_pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("frame pass"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: color_view,
                    depth_slice: None,
                    resolve_target: None,
                    ops: wgpu::Operations { load: wgpu::LoadOp::Clear(wgpu::Color { r: red, g: green, b: blue, a: alpha }), store: wgpu::StoreOp::Store },
                })],
                depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                    view: depth_view,
                    depth_ops: Some(wgpu::Operations { load: wgpu::LoadOp::Clear(1.0), store: wgpu::StoreOp::Discard }),
                    stencil_ops: None,
                }),
                timestamp_writes: None,
                occlusion_query_set: None,
                multiview_mask: None,
            });
            if let Some(sky_box) = draw_list.sky_box {
                self.sky_box_pass.draw(&mut render_pass, &self.shared, sky_box);
            }
            self.terrain_pass.draw(&mut render_pass, &self.shared, &draw_list.terrain_patches);
            self.mesh_pass.draw(&mut render_pass, &self.shared, &camera_volume, &draw_list.meshes);
            self.tree_pass.draw(&mut render_pass, &self.shared, &camera_volume, &draw_list.trees);
            self.skinned_mesh_pass.draw(&mut render_pass, &self.shared, &draw_list.skinned_meshes);
            self.water_pass.draw(&mut render_pass, &self.shared, &draw_list.waters);
            self.grass_pass.draw(&mut render_pass, &self.shared, &camera_volume, &draw_list.grass);
            // After water and grass, so that both show through: a fading body hides from what is drawn after it.
            for body in draw_list.fading_bodies_from_behind(view.camera.pose.eye) {
                for stage in MeshStage::FADING {
                    self.mesh_pass.draw_fading(&mut render_pass, &self.shared, stage, &draw_list.meshes, body.meshes.clone());
                    self.skinned_mesh_pass.draw_fading(&mut render_pass, &self.shared, stage, &draw_list.skinned_meshes, body.skinned_meshes.clone());
                }
            }
            self.particle_pass.draw(&mut render_pass, &self.shared, &draw_list.particles);
            self.interface_pass.draw(&mut render_pass);
        }
        context.queue.submit([encoder.finish()]);
    }
}
