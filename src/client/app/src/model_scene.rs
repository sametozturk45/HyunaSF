//! What the model viewer shows: one model, an orbit camera around it and a text overlay. It draws into any
//! [`GpuContext`], so the window and the windowless screenshot share every line of it. The model is shown as a
//! static one ([`LoadedModel`]) unless the command line asks for an animation or for parts on its skeleton; then it
//! is an [`AnimatedModel`], optionally with an [`AnimationPlayback`] that the window advances in real time. With
//! `--effect` a `.mse` effect plays at the model's origin (or alone, in an otherwise empty scene).

use anyhow::{Context, Result};
use glam::{Mat4, Vec3};
use hyunasf_assets::client_pack::PackCollection;
use hyunasf_render::{AlphaMode, Camera, CameraAxes, DirectionalLight, DrawList, FrameOutcome, FrameView, GpuContext, OrbitCameraController, PerspectiveProjection, Renderer, TextDraw};

use crate::animated_model::{AnimatedModel, AnimationPlayback, PlaybackMode};
use crate::effect_loading::LoadedEffect;
use crate::game::particle_effect::EffectInstance;
use crate::font_discovery::{DiscoveredFont, TURKISH_LETTERS, discover_interface_font};
use crate::model_loading::LoadedModel;
use crate::pack_location::pack_directory;
use crate::resource_manager::{ResourceBudgets, ResourceManager};
use crate::viewer_options::{AnimationOptions, CameraPlacement, ViewerOptions};

const CLEAR_COLOR: [f32; 4] = [0.16, 0.18, 0.22, 1.0];
/// The old client's interface text size ("Tahoma:12"), in logical pixels; scaled by the monitor's scale factor.
const OVERLAY_FONT_SIZE: f32 = 12.0;
const OVERLAY_MARGIN: f32 = 10.0;
const ALPHA_CUTOUT_THRESHOLD: f32 = 0.5;
const WARNING_COLOR: [f32; 4] = [1.0, 0.75, 0.3, 1.0];
const HELP_COLOR: [f32; 4] = [0.8, 0.85, 0.9, 1.0];
/// Half the side of the box the camera frames when an effect plays without a model, in centimetres.
const EFFECT_FRAMING_HALF_EXTENT: f32 = 100.0;
/// The step an effect is played with up to the moment a screenshot shows: one frame of the old client.
const EFFECT_SEEK_STEP_SECONDS: f32 = 1.0 / 60.0;
/// The seed of the viewer's effect: the same command line always gives the same picture.
const EFFECT_SEED: u64 = 1;

/// The numbers of a model the overlay shows and the camera frames.
struct ModelSummary<'model> {
    pack_path: &'model str,
    mesh_count: usize,
    skinned_mesh_count: usize,
    vertex_count: usize,
    triangle_count: usize,
    bounds: (Vec3, Vec3),
}

/// The shown model, in one of the two ways of drawing it.
enum SceneModel {
    Static(LoadedModel),
    Animated {
        model: AnimatedModel,
        /// `None` leaves the model in its bind pose (parts without an animation).
        playback: Option<AnimationPlayback>,
    },
}

impl SceneModel {
    fn load(resources: &ResourceManager, context: &GpuContext, renderer: &Renderer, model_path: &str, animation: &AnimationOptions) -> Result<Self> {
        if !animation.is_requested() {
            return Ok(Self::Static(LoadedModel::load(resources, model_path, context, renderer)?));
        }
        let mut model = AnimatedModel::load(resources, context, renderer, model_path)?;
        for linked_part_path in &animation.linked_part_paths {
            model.add_linked_part(resources, context, renderer, linked_part_path)?;
        }
        for attached_part in &animation.attached_parts {
            model.attach_part(resources, context, renderer, &attached_part.model_path, &attached_part.bone_name)?;
        }
        let playback = match &animation.animation_path {
            Some(animation_path) => {
                let mut playback = AnimationPlayback::new(resources.animation_clip(animation_path)?, if animation.play_once { PlaybackMode::Once } else { PlaybackMode::Looping });
                playback.seek(animation.time_seconds);
                model.apply_playback(&playback);
                Some(playback)
            }
            None => None,
        };
        Ok(Self::Animated { model, playback })
    }

    fn summary(&self) -> ModelSummary<'_> {
        match self {
            Self::Static(model) => {
                let geometry = &model.geometry;
                ModelSummary {
                    pack_path: &geometry.pack_path,
                    mesh_count: geometry.meshes.len(),
                    skinned_mesh_count: geometry.skinned_mesh_count(),
                    vertex_count: geometry.vertex_count,
                    triangle_count: geometry.triangle_count,
                    bounds: geometry.bounds,
                }
            }
            Self::Animated { model, .. } => {
                let geometry = model.body_geometry();
                ModelSummary {
                    pack_path: &geometry.pack_path,
                    mesh_count: geometry.meshes.len(),
                    skinned_mesh_count: geometry.skinned_mesh_count(),
                    vertex_count: geometry.vertex_count,
                    triangle_count: geometry.triangle_count,
                    bounds: model.bind_bounds(),
                }
            }
        }
    }

    fn texture_paths(&self) -> Vec<&str> {
        match self {
            Self::Static(model) => model.texture_paths.iter().map(String::as_str).collect(),
            Self::Animated { model, .. } => model.texture_paths().collect(),
        }
    }

    fn warnings(&self) -> &[String] {
        match self {
            Self::Static(model) => &model.warnings,
            Self::Animated { model, .. } => &model.warnings,
        }
    }

    fn set_alpha_mode(&mut self, alpha_mode: AlphaMode) {
        match self {
            Self::Static(model) => model.set_alpha_mode(alpha_mode),
            Self::Animated { model, .. } => model.set_alpha_mode(alpha_mode),
        }
    }

    fn draw<'model>(&'model self, draw_list: &mut DrawList<'model>, model_matrix: Mat4) {
        match self {
            Self::Static(model) => model.draw(draw_list, model_matrix),
            Self::Animated { model, .. } => model.draw(draw_list, model_matrix),
        }
    }
}

/// The effect `--effect` plays, at the model's origin.
struct SceneEffect {
    loaded: LoadedEffect,
    instance: EffectInstance,
    /// Seconds played so far.
    played_seconds: f32,
}

impl SceneEffect {
    /// Loads the effect and plays it up to `start_seconds`, frame by frame.
    fn load(resources: &ResourceManager, context: &GpuContext, renderer: &Renderer, effect_path: &str, start_seconds: f32) -> Result<Self> {
        let loaded = LoadedEffect::load(resources, context, renderer, effect_path)?;
        let mut effect = Self { instance: loaded.start(EFFECT_SEED), loaded, played_seconds: 0.0 };
        let step_count = (start_seconds / EFFECT_SEEK_STEP_SECONDS).ceil().max(1.0);
        for _ in 0..step_count as u32 {
            effect.advance(start_seconds / step_count);
        }
        Ok(effect)
    }

    fn advance(&mut self, delta_seconds: f32) {
        self.instance.advance(delta_seconds, Mat4::IDENTITY);
        self.played_seconds += delta_seconds;
    }
}

pub struct ModelScene {
    renderer: Renderer,
    /// Owns the caches the model's geometry and textures live in.
    resources: ResourceManager,
    /// `None` when only an effect is shown.
    model: Option<SceneModel>,
    effect: Option<SceneEffect>,
    projection: PerspectiveProjection,
    pub orbit: OrbitCameraController,
    camera_placement: CameraPlacement,
    alpha_cutout_enabled: bool,
    font_description: String,
}

impl ModelScene {
    /// Opens the packs and the font and loads the model named by `options` for drawing into `context`.
    pub fn open(context: &GpuContext, options: &ViewerOptions) -> Result<Self> {
        let pack_directory = pack_directory()?;
        let packs = PackCollection::open(&pack_directory).with_context(|| format!("paket klasörü açılamadı: {}", pack_directory.display()))?;
        let resources = ResourceManager::new(packs, ResourceBudgets::default());
        let DiscoveredFont { face, path: font_path } = discover_interface_font()?;
        let font_description = format!("{} ({})", face.name().unwrap_or("?"), font_path.display());
        let renderer = Renderer::with_font(context, face);
        let model = options.model_path.as_deref().map(|model_path| SceneModel::load(&resources, context, &renderer, model_path, &options.animation)).transpose()?;
        let effect = options.effect.effect_path.as_deref().map(|effect_path| SceneEffect::load(&resources, context, &renderer, effect_path, options.effect.time_seconds)).transpose()?;

        let mut projection = PerspectiveProjection::game_default(1.0);
        projection.set_viewport_size(context.size().width, context.size().height);
        let orbit = Self::framing_orbit(model.as_ref(), &projection, &options.camera);
        let mut scene = Self { renderer, resources, model, effect, projection, orbit, camera_placement: options.camera, alpha_cutout_enabled: false, font_description };
        scene.set_alpha_cutout(options.alpha_cutout);
        Ok(scene)
    }

    /// The camera that shows the whole model (without one: the surroundings of the effect's origin), adjusted by
    /// what the command line asked for.
    fn framing_orbit(model: Option<&SceneModel>, projection: &PerspectiveProjection, placement: &CameraPlacement) -> OrbitCameraController {
        let bounds = model.map_or((Vec3::splat(-EFFECT_FRAMING_HALF_EXTENT), Vec3::splat(EFFECT_FRAMING_HALF_EXTENT)), |model| model.summary().bounds);
        let mut orbit = OrbitCameraController::framing_bounds(bounds.0, bounds.1, projection);
        if let Some(yaw_degrees) = placement.yaw_degrees {
            orbit.yaw_radians = yaw_degrees.to_radians();
        }
        if let Some(pitch_degrees) = placement.pitch_degrees {
            orbit.pitch_radians = 0.0;
            orbit.rotate(0.0, pitch_degrees.to_radians());
        }
        if let Some(distance_scale) = placement.distance_scale {
            orbit.distance *= distance_scale;
        }
        orbit
    }

    pub fn projection(&self) -> &PerspectiveProjection {
        &self.projection
    }

    /// Call after the context's target changed size.
    pub fn viewport_resized(&mut self, context: &GpuContext) {
        self.projection.set_viewport_size(context.size().width, context.size().height);
    }

    pub fn reset_view(&mut self) {
        self.orbit = Self::framing_orbit(self.model.as_ref(), &self.projection, &self.camera_placement);
    }

    pub fn toggle_alpha_cutout(&mut self) {
        self.set_alpha_cutout(!self.alpha_cutout_enabled);
    }

    fn set_alpha_cutout(&mut self, enabled: bool) {
        self.alpha_cutout_enabled = enabled;
        if let Some(model) = &mut self.model {
            model.set_alpha_mode(if enabled { AlphaMode::Cutout { threshold: ALPHA_CUTOUT_THRESHOLD } } else { AlphaMode::Opaque });
        }
    }

    /// Whether the picture changes without input (an animation or an effect is playing), so the window has to keep
    /// drawing.
    pub fn is_animating(&self) -> bool {
        matches!(&self.model, Some(SceneModel::Animated { playback: Some(playback), .. }) if !playback.is_finished()) || self.effect.as_ref().is_some_and(|effect| !effect.instance.is_over())
    }

    /// Moves the animation and the effect by `delta_seconds` of real time and poses the model. Does nothing for a
    /// model without either.
    pub fn advance(&mut self, delta_seconds: f32) {
        if let Some(SceneModel::Animated { model, playback: Some(playback) }) = &mut self.model {
            playback.advance(delta_seconds);
            model.apply_playback(playback);
        }
        if let Some(effect) = &mut self.effect {
            effect.advance(delta_seconds);
        }
    }

    /// The overlay line about the animation, when one plays.
    fn animation_line(&self) -> Option<String> {
        let Some(SceneModel::Animated { model, playback }) = &self.model else {
            return None;
        };
        Some(match playback {
            Some(playback) => {
                let clip = playback.clip();
                format!("Animasyon: {} · {:.2} / {:.2} sn · {} · {} kemik · {} parça", clip.pack_path, playback.sample_time(), clip.duration_seconds(), if playback.mode() == PlaybackMode::Looping { "döngülü" } else { "tek sefer" }, model.skeleton().bones.len(), model.part_count())
            }
            None => format!("Animasyon: yok (bind pozu) · {} kemik · {} parça", model.skeleton().bones.len(), model.part_count()),
        })
    }

    /// The lines shown in the top left corner: (text, color).
    fn overlay_lines(&self, context: &GpuContext) -> Vec<(String, [f32; 4])> {
        let texture_statistics = self.resources.texture_statistics();
        let mut lines = Vec::new();
        if let Some(model) = &self.model {
            let summary = model.summary();
            let extent = summary.bounds.1 - summary.bounds.0;
            lines.push((format!("Model: {}", summary.pack_path), TextDraw::WHITE));
            lines.push((format!("{} mesh ({} iskeletli) · {} köşe · {} üçgen · boyut {:.0} x {:.0} x {:.0} cm", summary.mesh_count, summary.skinned_mesh_count, summary.vertex_count, summary.triangle_count, extent.x, extent.y, extent.z), TextDraw::WHITE));
            lines.extend(self.animation_line().map(|line| (line, TextDraw::WHITE)));
            lines.extend(model.texture_paths().into_iter().map(|path| (format!("Doku: {path}"), TextDraw::WHITE)));
            lines.extend(model.warnings().iter().map(|warning| (format!("Uyarı: {warning}"), WARNING_COLOR)));
        }
        if let Some(effect) = &self.effect {
            let data = &effect.loaded.data;
            lines.push((format!("Efekt: {} · {:.2} sn · {} parçacık sistemi ({} mesh, {} ışık öğesi çizilmiyor) · {} canlı parçacık{}", effect.loaded.pack_path, effect.played_seconds, data.particles.len(), data.meshes.len(), data.lights.len(), effect.instance.particle_count(), if effect.instance.is_over() { " · bitti" } else { "" }), TextDraw::WHITE));
            lines.extend(effect.loaded.warnings.iter().map(|warning| (format!("Uyarı: {warning}"), WARNING_COLOR)));
        }
        lines.push((format!("Alfa kesme: {}", if self.alpha_cutout_enabled { "açık" } else { "kapalı" }), TextDraw::WHITE));
        lines.push((format!("Doku önbelleği: {} doku · {:.1} MB", texture_statistics.resident_count, texture_statistics.resident_bytes as f64 / (1024.0 * 1024.0)), HELP_COLOR));
        lines.push((format!("Ekran kartı: {}", context.adapter_description()), HELP_COLOR));
        lines.push((format!("Yazı tipi: {} · {TURKISH_LETTERS}", self.font_description), HELP_COLOR));
        lines.push(("Sol tuş: döndür · Sağ tuş: kaydır · Tekerlek: yakınlaş · C: alfa kesme · R: görünümü sıfırla · Esc: çıkış".to_string(), HELP_COLOR));
        lines
    }

    /// Draws one frame into `context`. `scale_factor` is the monitor's (1 for screenshots); it sizes the overlay.
    pub fn render(&mut self, context: &mut GpuContext, scale_factor: f32) -> FrameOutcome {
        let font_size = (OVERLAY_FONT_SIZE * scale_factor).round();
        let margin = OVERLAY_MARGIN * scale_factor;
        let lines = self.overlay_lines(context);
        let line_height = self.renderer.measure_text("", font_size)[1];

        let mut draw_list = DrawList::new();
        if let Some(model) = &self.model {
            model.draw(&mut draw_list, Mat4::IDENTITY);
        }
        if let Some(effect) = &self.effect {
            effect.loaded.draw(&effect.instance, &CameraAxes::of(&self.orbit.pose()), &mut draw_list);
        }
        for (line_index, (text, color)) in lines.into_iter().enumerate() {
            draw_list.draw_text(TextDraw::new(text, [margin, margin + line_index as f32 * line_height], font_size).with_color(color));
        }
        let view = FrameView::new(Camera { pose: self.orbit.pose(), projection: self.projection }, DirectionalLight::default(), CLEAR_COLOR);
        self.renderer.render(context, &view, &draw_list)
    }
}
