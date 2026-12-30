//! A map being shown: its description, the blocks loaded around a focus point (terrain, water, buildings), its
//! light, fog and sky box. The map viewer focuses it on a free camera, the game on the player's character.

use std::collections::HashSet;
use std::sync::Arc;
use std::time::{Duration, Instant};

use anyhow::Result;
use hyunasf_render::{AlphaMode, Camera, CameraAxes, CameraPose, DrawList, FrameView, GpuContext, GpuHandle, GpuSkyBox, GpuTerrainGrid, GrassView, MeshMaterial, Renderer, ShadowView, TreeView, WaterDraw, WorldResourceFactory, wind_matrices};

use crate::background_loader::BackgroundLoader;
use crate::map_coordinates::{BLOCK_SIDE_LENGTH, BlockCoordinates, MapPosition, blocks_around};
use crate::map_effects::MapEffects;
use crate::map_grass::MapGrass;
use crate::map_loading::{EnvironmentView, LoadedTerrainBlock, MapDescription, TerrainBlockContext};
use crate::map_objects::UndrawnObjectCounts;
use crate::resource_manager::ResourceManager;
use crate::sky_box::{LoadedSkyBox, SkyBoxPlan, load_sky_box};
use crate::terrain_geometry::{BLOCK_VERTICES_PER_SIDE, WATER_TEXTURE_SCALE};

/// The animated water texture: 30 frames, 70 ms each (`CMapOutdoor::LoadWaterTexture`, `RenderWater`).
const WATER_FRAME_COUNT: usize = 30;
const WATER_FRAME_DURATION: Duration = Duration::from_millis(70);
/// Water when its texture can not be loaded.
const MISSING_WATER_COLOR: [u8; 4] = [60, 110, 150, 255];
/// Block rings loaded around the focus when the map has no fog to hide the edge.
const BLOCK_RADIUS_WITHOUT_FOG: u16 = 2;
const MAXIMUM_AUTOMATIC_BLOCK_RADIUS: u16 = 3;
/// How strongly the wind moves the trees: the old client's environment default (`fWindStrength` 0.2, which no
/// environment file changes) times the branch factor of the wind setting its settings file comes with (`WIND_LEVEL 3`
/// of `metin2.cfg`: 7). The largest lean of a branch is 12.5 degrees per unit.
const TREE_WIND_STRENGTH: f32 = 0.2 * 7.0;
/// How far the same wind setting moves the grass, in centimetres (`CMapOutdoor::RenderGrass`).
const GRASS_WIND_STRENGTH: f32 = 45.0;
/// The light the grass gets whatever the sun does: the ambient constant the characters drawn before it leave behind
/// (`CActorInstance::OnRender`, pixel shader constant 3; `RenderGrass` sets none of its own).
const GRASS_AMBIENT: f32 = 0.4;

fn water_texture_path(frame: usize) -> String {
    format!("d:/ymir work/special/water/{:02}.dds", frame + 1)
}

/// How many blocks around the focus block must be loaded so that the ground reaches at least `view_distance`.
pub fn block_radius_for_view_distance(view_distance: f32) -> u16 {
    ((view_distance / BLOCK_SIDE_LENGTH).ceil() as u16).clamp(1, MAXIMUM_AUTOMATIC_BLOCK_RADIUS)
}

/// Numbers about what is loaded, for overlays and console summaries.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct MapWorldStatistics {
    pub visible_block_count: usize,
    pub layer_count: usize,
    pub water_block_count: usize,
    pub model_count: usize,
    pub tree_count: usize,
    pub effect_count: usize,
    /// Tufts of grass near enough to be seen.
    pub grass_tuft_count: usize,
    /// Effects playing in view, and the particles they show.
    pub seen_effect_count: usize,
    pub seen_particle_count: usize,
    pub undrawn: UndrawnObjectCounts,
}

/// Hands out a block, or `None` for one the map does not have or that can not be read.
type BlockLoader = BackgroundLoader<BlockCoordinates, Option<Arc<LoadedTerrainBlock>>>;

pub struct MapWorld {
    grid: Arc<GpuTerrainGrid>,
    map: Arc<MapDescription>,
    environment: EnvironmentView,
    /// `None` for a map whose environment draws no sky; the frame's clear color is its background then.
    sky_box: Option<GpuSkyBox>,
    /// What could not be read for the sky box.
    sky_box_problems: Vec<String>,
    block_radius: u16,
    /// The blocks drawn this frame, nearest to the focus first.
    visible_blocks: Vec<Arc<LoadedTerrainBlock>>,
    /// Brings the blocks [`Self::follow`] comes near; started when it first needs one.
    block_loader: Option<BlockLoader>,
    /// Blocks the loader could not bring; they are not asked for again.
    unavailable_blocks: HashSet<BlockCoordinates>,
    /// How many blocks [`Self::prepare_focus`] asked for.
    prepared_block_count: usize,
    /// What the effects of the visible blocks are doing.
    effects: MapEffects,
    grass: MapGrass,
    /// Where the character was last, in the middle of the grass.
    focus: MapPosition,
    /// One material per water animation frame, made on first use.
    water_materials: Vec<Option<MeshMaterial>>,
    /// The water material of the frame being drawn, set by [`Self::prepare_frame`].
    current_water_material: Option<MeshMaterial>,
    opened_at: Instant,
    /// Time the last change of the visible blocks took (reading, decoding, uploading).
    last_block_load_duration: Duration,
}

/// [`MapWorld::ground_height`] with `blocks` as the loaded ones of `map`.
fn ground_height_on(blocks: &[Arc<LoadedTerrainBlock>], map: &MapDescription, position: MapPosition) -> Option<f32> {
    let (coordinates, local) = position.locate_block(map.block_count())?;
    let terrain_height = blocks.iter().find(|block| block.coordinates == coordinates)?.height_at(local, map.setting.height_scale)?;
    let world_point = position.to_world(terrain_height).truncate();
    let surface_height = blocks.iter().filter_map(|block| block.objects.surface_height_at(world_point)).reduce(f32::max);
    Some(surface_height.map_or(terrain_height, |surface_height| surface_height.max(terrain_height)))
}

impl MapWorld {
    /// Reads the description of map `map_name`. No block is loaded until [`Self::focus_on`]. `block_radius` is the
    /// number of block rings kept around the focus; `None` picks it from the map's fog distance.
    pub fn open(context: &GpuContext, renderer: &Renderer, resources: &ResourceManager, map_name: &str, block_radius: Option<u16>) -> Result<Self> {
        let map = MapDescription::load(resources.packs(), map_name)?;
        let environment = EnvironmentView::from_environment(map.environment.as_ref());
        let sky_box_plan = map.environment.as_ref().and_then(|map_environment| SkyBoxPlan::from_environment(&map_environment.sky_box, environment.clear_color));
        let (sky_box, sky_box_problems) = match sky_box_plan.map(|plan| load_sky_box(context, renderer, resources, &plan)) {
            Some(LoadedSkyBox { sky_box, problems }) => (Some(sky_box), problems),
            None => (None, Vec::new()),
        };
        let block_radius = block_radius.unwrap_or_else(|| environment.fog.map_or(BLOCK_RADIUS_WITHOUT_FOG, |fog| block_radius_for_view_distance(fog.far_distance)));
        let grass = MapGrass::of_map(context, renderer, resources, &map.name);
        Ok(Self {
            grid: Arc::new(GpuTerrainGrid::new(&context.device, BLOCK_VERTICES_PER_SIDE)),
            map: Arc::new(map),
            environment,
            sky_box,
            sky_box_problems,
            block_radius,
            visible_blocks: Vec::new(),
            block_loader: None,
            unavailable_blocks: HashSet::new(),
            prepared_block_count: 0,
            effects: MapEffects::default(),
            grass,
            focus: MapPosition::new(0.0, 0.0),
            water_materials: vec![None; WATER_FRAME_COUNT],
            current_water_material: None,
            opened_at: Instant::now(),
            last_block_load_duration: Duration::ZERO,
        })
    }

    pub fn map(&self) -> &MapDescription {
        &self.map
    }

    pub fn environment(&self) -> &EnvironmentView {
        &self.environment
    }

    pub fn block_radius(&self) -> u16 {
        self.block_radius
    }

    pub fn last_block_load_duration(&self) -> Duration {
        self.last_block_load_duration
    }

    /// Everything that could not be read: the map's own files first, then those of the visible blocks.
    pub fn problems(&self) -> impl Iterator<Item = &String> {
        self.map.problems.iter().chain(&self.sky_box_problems).chain(&self.grass.problems).chain(self.visible_blocks.iter().flat_map(|block| &block.problems))
    }

    pub fn statistics(&self) -> MapWorldStatistics {
        let mut statistics = MapWorldStatistics { visible_block_count: self.visible_blocks.len(), ..MapWorldStatistics::default() };
        for block in &self.visible_blocks {
            statistics.layer_count += block.layer_count();
            statistics.water_block_count += usize::from(block.water.is_some());
            statistics.model_count += block.objects.models.len();
            statistics.tree_count += block.objects.tree_count();
            statistics.effect_count += block.objects.effects.len();
            statistics.undrawn.trees += block.objects.undrawn.trees;
            statistics.undrawn.effects += block.objects.undrawn.effects;
            statistics.undrawn.unknown += block.objects.undrawn.unknown;
            statistics.undrawn.missing += block.objects.undrawn.missing;
        }
        (statistics.seen_effect_count, statistics.seen_particle_count) = self.effects.seen_counts();
        statistics.grass_tuft_count = self.grass.tuft_count();
        statistics
    }

    /// The block under `position`; a position outside the map counts for the nearest edge block.
    fn block_at(&self, position: MapPosition) -> BlockCoordinates {
        let (count_x, count_y) = self.map.block_count();
        let clamped = MapPosition::new(position.x.clamp(0.0, f32::from(count_x) * BLOCK_SIDE_LENGTH), position.y.clamp(0.0, f32::from(count_y) * BLOCK_SIDE_LENGTH));
        clamped.locate_block((count_x, count_y)).map_or(BlockCoordinates { x: 0, y: 0 }, |(block, _)| block)
    }

    /// Makes the visible blocks the ring around `position` at once. Blocks already in the cache cost a lookup; new
    /// ones are read and uploaded here, which stops the frame: for entering a map. Blocks the map does not have are
    /// simply absent.
    pub fn focus_on(&mut self, context: &GpuContext, renderer: &Renderer, resources: &ResourceManager, position: MapPosition) {
        self.focus = position;
        let wanted = blocks_around(self.block_at(position), self.block_radius, self.map.block_count());
        if wanted.iter().eq(self.visible_blocks.iter().map(|block| &block.coordinates)) {
            return;
        }
        let started = Instant::now();
        let loads_before = resources.terrain_block_statistics().loads;
        let block_context = TerrainBlockContext { gpu: context, factory: renderer, grid: &self.grid, map: &self.map };
        let visible_blocks: Vec<Arc<LoadedTerrainBlock>> = wanted.into_iter().filter_map(|coordinates| resources.terrain_block(&block_context, coordinates).ok()).collect();
        if resources.terrain_block_statistics().loads > loads_before {
            self.last_block_load_duration = started.elapsed();
        }
        self.visible_blocks = visible_blocks;
    }

    /// Starts loading the ring around `position` in the background, for a map that is not shown yet; [`Self::prepared_share`]
    /// says how far that is. Without a background loader nothing is loaded ahead and [`Self::focus_on`] does it all.
    pub fn prepare_focus(&mut self, context: &GpuContext, renderer: &Renderer, resources: &Arc<ResourceManager>, position: MapPosition) {
        self.focus = position;
        let wanted = blocks_around(self.block_at(position), self.block_radius, self.map.block_count());
        self.prepared_block_count = if self.request_blocks(context, renderer, resources, wanted.iter().copied()) { wanted.len() } else { 0 };
    }

    /// Takes in the blocks that arrived since the last call. Returns the share (0 to 1) of what [`Self::prepare_focus`]
    /// asked for that is there; at 1 [`Self::focus_on`] finds everything in the cache.
    pub fn prepared_share(&mut self) -> f32 {
        for (coordinates, block) in self.block_loader.as_mut().map(BlockLoader::take_finished).unwrap_or_default() {
            match block {
                Some(block) => self.visible_blocks.push(block),
                None => {
                    self.unavailable_blocks.insert(coordinates);
                }
            }
        }
        let is_loader_gone = self.block_loader.as_ref().is_none_or(BlockLoader::is_broken);
        if self.prepared_block_count == 0 || is_loader_gone {
            return 1.0;
        }
        ((self.visible_blocks.len() + self.unavailable_blocks.len()) as f32 / self.prepared_block_count as f32).min(1.0)
    }

    /// Keeps the visible blocks the ring around `position` while it moves, without stopping the frame: blocks that
    /// come into the ring are loaded in the background and appear when they are ready. They enter it at the far end
    /// of the view, where the fog is complete. Only a jump onto a block that is not there yet waits for the whole
    /// ring, as entering the map does: a character needs ground to stand on.
    pub fn follow(&mut self, context: &GpuContext, renderer: &Renderer, resources: &Arc<ResourceManager>, position: MapPosition) {
        self.focus = position;
        for (coordinates, block) in self.block_loader.as_mut().map(BlockLoader::take_finished).unwrap_or_default() {
            match block {
                // One that the ring has left meanwhile goes below; the cache of the resources still has it.
                Some(block) => self.visible_blocks.push(block),
                None => {
                    self.unavailable_blocks.insert(coordinates);
                }
            }
        }
        let center = self.block_at(position);
        let mut wanted = blocks_around(center, self.block_radius, self.map.block_count());
        wanted.retain(|coordinates| !self.unavailable_blocks.contains(coordinates));
        if wanted.iter().eq(self.visible_blocks.iter().map(|block| &block.coordinates)) {
            return;
        }
        let present: Vec<Option<Arc<LoadedTerrainBlock>>> = wanted.iter().map(|coordinates| self.visible_blocks.iter().find(|block| block.coordinates == *coordinates).cloned()).collect();
        let is_ground_missing = wanted.first() == Some(&center) && present.first().is_some_and(Option::is_none);
        let missing = wanted.iter().zip(&present).filter(|(_, block)| block.is_none()).map(|(coordinates, _)| *coordinates);
        if is_ground_missing || !self.request_blocks(context, renderer, resources, missing) {
            self.focus_on(context, renderer, resources, position);
            return;
        }
        self.visible_blocks = present.into_iter().flatten().collect();
    }

    /// Asks the background loader for blocks; `false` when there is none to ask (the system gave it no thread, or it
    /// broke down).
    fn request_blocks(&mut self, context: &GpuContext, renderer: &Renderer, resources: &Arc<ResourceManager>, mut missing: impl Iterator<Item = BlockCoordinates>) -> bool {
        if self.block_loader.is_none() {
            let (gpu, factory): (GpuHandle, WorldResourceFactory) = ((**context).clone(), (**renderer).clone());
            let (grid, map, resources) = (self.grid.clone(), self.map.clone(), resources.clone());
            let load = move |coordinates| resources.terrain_block(&TerrainBlockContext { gpu: &gpu, factory: &factory, grid: &grid, map: &map }, coordinates).ok();
            self.block_loader = BlockLoader::start("map blocks", load).ok();
        }
        self.block_loader.as_mut().is_some_and(|loader| missing.all(|coordinates| loader.request(coordinates)))
    }

    /// The height (world z) a character stands at on a map position, when its block is among the visible ones:
    /// the terrain, or the walkable surface of an object over it (a bridge, a stair) when that is higher
    /// (`CMapOutdoor::GetHeight`). An object may reach over the edge of its block, so every visible block's
    /// objects are asked.
    pub fn ground_height(&self, position: MapPosition) -> Option<f32> {
        ground_height_on(&self.visible_blocks, &self.map, position)
    }

    /// Whether a character may stand at a map position: not outside the map and not on blocked ground. Ground of
    /// a block that is not loaded counts as open (the blocks around the played character always are loaded).
    pub fn is_walkable(&self, position: MapPosition) -> bool {
        let Some((coordinates, local)) = position.locate_block(self.map.block_count()) else {
            return false;
        };
        self.visible_blocks.iter().find(|block| block.coordinates == coordinates).is_none_or(|block| !block.is_blocked_at(local))
    }

    /// Whether nobody may fight at a map position (`CInstanceBase::IsInSafe`). Ground of a block that is not loaded
    /// does not count as such.
    pub fn is_safe_zone(&self, position: MapPosition) -> bool {
        let Some((coordinates, local)) = position.locate_block(self.map.block_count()) else {
            return false;
        };
        self.visible_blocks.iter().find(|block| block.coordinates == coordinates).is_some_and(|block| block.is_safe_zone_at(local))
    }

    /// Call once per frame before [`Self::draw`]: picks the water animation frame of this moment and
    /// grows the grass around the character.
    pub fn prepare_frame(&mut self, context: &GpuContext, renderer: &Renderer, resources: &ResourceManager) -> Result<()> {
        let frame = (self.opened_at.elapsed().as_millis() / WATER_FRAME_DURATION.as_millis()) as usize % WATER_FRAME_COUNT;
        if self.water_materials[frame].is_none() {
            let texture = match resources.texture(context, &water_texture_path(frame)) {
                Ok(texture) => texture,
                Err(_) => resources.solid_color_texture(context, MISSING_WATER_COLOR)?,
            };
            self.water_materials[frame] = Some(renderer.create_material(context, &texture, AlphaMode::Opaque));
        }
        self.current_water_material = self.water_materials[frame].clone();
        let (blocks, map) = (&self.visible_blocks, &self.map);
        let block_at = |place: MapPosition| {
            let (coordinates, local) = place.locate_block(map.block_count())?;
            Some((blocks.iter().find(|block| block.coordinates == coordinates)?, local))
        };
        let grass_height = |place: MapPosition| block_at(place).filter(|(block, local)| block.has_grass_at(*local)).and_then(|_| ground_height_on(blocks, map, place));
        self.grass.follow(context, self.focus, map.block_count(), |place| block_at(place).is_some(), grass_height);
        Ok(())
    }

    /// Plays the effects standing on the map that `camera` sees `elapsed_seconds` further; once per frame.
    pub fn advance_effects(&mut self, camera: &Camera, elapsed_seconds: f32) {
        self.effects.advance(self.visible_blocks.iter().map(|block| (block.coordinates, block.objects.effects.as_slice())), camera, elapsed_seconds);
    }

    /// Adds the sky box and the ground, the buildings, the trees, the effects, the water and the grass of the visible blocks to
    /// `draw_list`, as `camera` sees them: detail is kept around what it looks at.
    pub fn draw<'world>(&'world self, draw_list: &mut DrawList<'world>, camera: &CameraPose) {
        self.grass.draw(draw_list);
        let (focus, axes) = (camera.target, CameraAxes::of(camera));
        if let Some(sky_box) = &self.sky_box {
            draw_list.draw_sky_box(sky_box);
        }
        for block in &self.visible_blocks {
            draw_list.draw_terrain_patch(&block.patch);
            block.objects.draw(draw_list, focus);
            self.effects.draw(block.coordinates, &block.objects.effects, &axes, draw_list);
            if let (Some(water), Some(material)) = (&block.water, &self.current_water_material) {
                draw_list.draw_water(WaterDraw { mesh: water, origin: block.coordinates.world_origin(), material, texture_scale: WATER_TEXTURE_SCALE });
            }
        }
    }

    /// The frame settings of this map (light, fog) seen through `camera`.
    pub fn frame_view(&self, camera: Camera) -> FrameView {
        let elapsed_seconds = self.opened_at.elapsed().as_secs_f32();
        let character_position = self.focus.to_world(self.ground_height(self.focus).unwrap_or(camera.pose.target.z));
        FrameView {
            camera,
            light: self.environment.light,
            character_light: self.environment.character_light,
            terrain_light: self.environment.terrain_light,
            // The shadow maps follow what the camera looks at (the played character, in the game).
            shadows: self.environment.light_travel.and_then(|light_travel| ShadowView::around(camera.pose.target, light_travel)),
            clear_color: self.environment.clear_color,
            fog: self.environment.fog,
            character_highlight_color: self.environment.character_highlight_color,
            elapsed_seconds,
            grass: GrassView { character_position, wind_strength: GRASS_WIND_STRENGTH, light_color: self.environment.foliage_light.color, ambient_color: [GRASS_AMBIENT; 3] },
            trees: TreeView {
                wind_matrices: wind_matrices(TREE_WIND_STRENGTH, elapsed_seconds),
                bark_light_color: self.environment.bark_light.color,
                bark_ambient_color: self.environment.bark_light.ambient_color,
                foliage_light_color: self.environment.foliage_light.color,
                foliage_ambient_color: self.environment.foliage_light.ambient_color,
            },
        }
    }
}

#[cfg(test)]
#[path = "../../../../tests/unit/client/app/map_world.rs"]
mod tests;
