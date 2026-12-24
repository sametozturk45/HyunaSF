//! What the map viewer shows: a [`MapWorld`] around a free camera and a text overlay. It draws into any
//! [`GpuContext`], so the window and the windowless screenshot share it.

use anyhow::{Context, Result};
use glam::Vec3;
use hyunasf_assets::client_pack::PackCollection;
use hyunasf_render::{Camera, DrawList, FrameOutcome, FreeCameraController, GpuContext, PerspectiveProjection, Renderer, TextDraw};

use crate::font_discovery::{DiscoveredFont, discover_interface_font};
use crate::map_coordinates::MapPosition;
use crate::map_loading::MapDescription;
use crate::map_viewer_options::{MapCameraPlacement, MapViewerOptions};
use crate::map_world::MapWorld;
use crate::pack_location::pack_directory;
use crate::resource_manager::{ResourceBudgets, ResourceManager};

/// The old client's interface text size ("Tahoma:12"), in logical pixels; scaled by the monitor's scale factor.
const OVERLAY_FONT_SIZE: f32 = 12.0;
const OVERLAY_MARGIN: f32 = 10.0;
const WARNING_COLOR: [f32; 4] = [1.0, 0.75, 0.3, 1.0];
const HELP_COLOR: [f32; 4] = [0.85, 0.9, 0.95, 1.0];
/// Where the camera starts when the command line does not say: above the middle of the map, looking north and down.
const DEFAULT_CAMERA_HEIGHT: f32 = 3000.0;
const DEFAULT_CAMERA_PITCH_DEGREES: f32 = -25.0;

pub struct MapScene {
    renderer: Renderer,
    resources: ResourceManager,
    world: MapWorld,
    projection: PerspectiveProjection,
    pub camera: FreeCameraController,
}

impl MapScene {
    /// Opens the packs and the font, reads the map named by `options` and loads the blocks around the camera.
    pub fn open(context: &GpuContext, options: &MapViewerOptions) -> Result<Self> {
        let pack_directory = pack_directory()?;
        let packs = PackCollection::open(&pack_directory).with_context(|| format!("paket klasörü açılamadı: {}", pack_directory.display()))?;
        let resources = ResourceManager::new(packs, ResourceBudgets::default());
        let DiscoveredFont { face, .. } = discover_interface_font()?;
        let renderer = Renderer::with_font(context, face);
        let world = MapWorld::open(context, &renderer, &resources, &options.map_name, options.block_radius)?;

        let mut projection = PerspectiveProjection::game_default(1.0);
        projection.set_viewport_size(context.size().width, context.size().height);
        let center = world.map().center();
        let placement = options.camera.unwrap_or(MapCameraPlacement { map_x: center.x, map_y: center.y, height_above_ground: DEFAULT_CAMERA_HEIGHT, yaw_degrees: 0.0, pitch_degrees: DEFAULT_CAMERA_PITCH_DEGREES });
        let camera = FreeCameraController::new(MapPosition::new(placement.map_x, placement.map_y).to_world(0.0), placement.yaw_degrees.to_radians(), placement.pitch_degrees.to_radians());

        let mut scene = Self { renderer, resources, world, projection, camera };
        // The camera's height is given above the ground, which is only known once its block is loaded.
        scene.focus_world_on_camera(context);
        let ground_height = scene.world.ground_height(MapPosition::from_world(scene.camera.position)).unwrap_or(0.0);
        scene.camera.position.z = ground_height + placement.height_above_ground;
        Ok(scene)
    }

    pub fn map(&self) -> &MapDescription {
        self.world.map()
    }

    /// Everything that could not be read: the map's own files first, then those of the visible blocks.
    pub fn problems(&self) -> impl Iterator<Item = &String> {
        self.world.problems()
    }

    /// Call after the context's target changed size.
    pub fn viewport_resized(&mut self, context: &GpuContext) {
        self.projection.set_viewport_size(context.size().width, context.size().height);
    }

    fn focus_world_on_camera(&mut self, context: &GpuContext) {
        self.world.focus_on(context, &self.renderer, &self.resources, MapPosition::from_world(self.camera.position));
    }

    /// The lines shown in the top left corner: (text, color).
    fn overlay_lines(&self, context: &GpuContext) -> Vec<(String, [f32; 4])> {
        let position = MapPosition::from_world(self.camera.position);
        let map = self.world.map();
        let (count_x, count_y) = map.block_count();
        let statistics = self.world.statistics();
        let block_statistics = self.resources.terrain_block_statistics();
        let texture_statistics = self.resources.texture_statistics();
        let megabytes = |bytes: u64| bytes as f64 / (1024.0 * 1024.0);
        let problem_count = self.problems().count();
        let mut lines = vec![
            (format!("Harita: {} · {count_x} x {count_y} blok · yükseklik ölçeği {}", map.name, map.setting.height_scale), TextDraw::WHITE),
            (format!("Kamera: harita ({:.0}, {:.0}) · z {:.0} · yaw {:.0}° · pitch {:.0}°", position.x, position.y, self.camera.position.z, self.camera.yaw_radians.to_degrees(), self.camera.pitch_radians.to_degrees()), TextDraw::WHITE),
            (format!("Görünen: {} blok (halka {}) · {} doku katmanı (çizim çağrısı) · {} blokta su", statistics.visible_block_count, self.world.block_radius(), statistics.layer_count, statistics.water_block_count), TextDraw::WHITE),
            (format!("Nesneler: {} bina, {} ağaç, {} çimen demeti çiziliyor · {} efekt ({} tanesi görünüyor, {} parçacık) · çizilmeyen: {} ağaç, {} efekt (okunamadı), {} bilinmeyen, {} dosyası olmayan", statistics.model_count, statistics.tree_count, statistics.grass_tuft_count, statistics.effect_count, statistics.seen_effect_count, statistics.seen_particle_count, statistics.undrawn.trees, statistics.undrawn.effects, statistics.undrawn.unknown, statistics.undrawn.missing), TextDraw::WHITE),
            (format!("Bellek: arazi {:.1} MB ({} blok) · doku {:.1} MB ({} doku) · son blok yükleme {:.0} ms", megabytes(block_statistics.resident_bytes), block_statistics.resident_count, megabytes(texture_statistics.resident_bytes), texture_statistics.resident_count, self.world.last_block_load_duration().as_secs_f64() * 1000.0), HELP_COLOR),
            (format!("Ekran kartı: {}", context.adapter_description()), HELP_COLOR),
        ];
        if problem_count > 0 {
            let first = self.problems().next().cloned().unwrap_or_default();
            lines.push((format!("Uyarı: {problem_count} dosya sorunu (ilki: {first})"), WARNING_COLOR));
        }
        lines.push(("W/A/S/D: uç · Q/E: alçal/yüksel · Shift: hızlı · Sol tuş: bak · Esc: çıkış".to_string(), HELP_COLOR));
        lines
    }

    /// One line about what was loaded, for the screenshot's console output and performance notes.
    pub fn load_summary(&self) -> String {
        let block_statistics = self.resources.terrain_block_statistics();
        let texture_statistics = self.resources.texture_statistics();
        format!("{} blok {:.0} ms'de yüklendi · arazi belleği {:.1} MB · {} doku {:.1} MB · {} doku katmanı", block_statistics.resident_count, self.world.last_block_load_duration().as_secs_f64() * 1000.0, block_statistics.resident_bytes as f64 / (1024.0 * 1024.0), texture_statistics.resident_count, texture_statistics.resident_bytes as f64 / (1024.0 * 1024.0), self.world.statistics().layer_count)
    }

    /// Plays the map's effects `elapsed_seconds` further. Returns whether any is in view, that is, whether the next
    /// frame will look different.
    pub fn advance_effects(&mut self, elapsed_seconds: f32) -> bool {
        self.world.advance_effects(&Camera { pose: self.camera.pose(), projection: self.projection }, elapsed_seconds);
        self.world.statistics().seen_effect_count > 0
    }

    /// Draws one frame into `context`. `scale_factor` is the monitor's (1 for screenshots); it sizes the overlay.
    pub fn render(&mut self, context: &mut GpuContext, scale_factor: f32) -> Result<FrameOutcome> {
        self.focus_world_on_camera(context);
        self.world.prepare_frame(context, &self.renderer, &self.resources)?;
        let font_size = (OVERLAY_FONT_SIZE * scale_factor).round();
        let margin = OVERLAY_MARGIN * scale_factor;
        let lines = self.overlay_lines(context);
        let line_height = self.renderer.measure_text("", font_size)[1];

        let mut draw_list = DrawList::new();
        self.world.draw(&mut draw_list, &self.camera.pose());
        for (line_index, (text, color)) in lines.into_iter().enumerate() {
            draw_list.draw_text(TextDraw::new(text, [margin, margin + line_index as f32 * line_height], font_size).with_color(color));
        }
        let view = self.world.frame_view(Camera { pose: self.camera.pose(), projection: self.projection });
        Ok(self.renderer.render(context, &view, &draw_list))
    }

    /// Moves the camera by distances along its view direction, to its right and straight up.
    pub fn fly(&mut self, forward_distance: f32, right_distance: f32, up_distance: f32) {
        self.camera.fly(forward_distance, right_distance, up_distance);
    }

    /// World position the camera is at.
    pub fn camera_position(&self) -> Vec3 {
        self.camera.position
    }
}
