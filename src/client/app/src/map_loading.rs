//! Maps for drawing: the map's description (settings, texture set, environment) is read once, its blocks are
//! turned into GPU resources one at a time as the camera comes near (through the [`ResourceManager`]'s cache).

use std::sync::Arc;

use anyhow::{Context, Result, anyhow, bail};
use glam::Vec3;
use hyunasf_assets::client_pack::PackCollection;
use hyunasf_assets::formats::terrain::attribute_map::{ATTRIBUTE_SIDE, AttributeFlags, AttributeMap};
use hyunasf_assets::formats::terrain::environment::{DirectionalLight as EnvironmentLight, Environment};
use hyunasf_assets::formats::terrain::height_map::HeightMap;
use hyunasf_assets::formats::terrain::map::{TerrainBlock, block_file_path};
use hyunasf_assets::formats::terrain::map_setting::{MapProperty, MapSetting};
use hyunasf_assets::formats::terrain::texture_set::TextureSet;
use hyunasf_assets::formats::terrain::tile_map::ALPHA_TEXTURE_SIDE;
use hyunasf_render::{DirectionalLight, Fog, GpuHandle, GpuTerrainGrid, GpuTerrainPatch, GpuTexture, GpuWaterMesh, TerrainLayerDescription, TerrainLight, TerrainPatchDescription, WorldResourceFactory};

use crate::map_coordinates::{BLOCK_SIDE_LENGTH, BlockCoordinates, MapPosition};
use crate::map_objects::BlockObjects;
use crate::resource_manager::ResourceManager;
use crate::terrain_geometry::{terrain_vertices, texture_transform, used_texture_numbers, water_surface};
use crate::terrain_normal_maps::{DETAIL_NORMAL_MAP_PATH, normal_map_path};

/// What is known about a map before any block is loaded.
pub struct MapDescription {
    /// The map's folder name (`metin2_map_a1`).
    pub name: String,
    /// The folder the data comes from: the parent map's for copied maps, otherwise `name`.
    pub data_directory: String,
    pub setting: MapSetting,
    /// `None` when the texture set is missing or broken (the ground is then drawn plain).
    pub texture_set: Option<TextureSet>,
    /// `None` when no environment file was found or it is broken (default light, no fog).
    pub environment: Option<Environment>,
    /// What could not be read, one sentence each.
    pub problems: Vec<String>,
}

impl MapDescription {
    /// Reads `mapproperty.txt`, `setting.txt`, the texture set and the environment of map `name`, following the
    /// same rules as `TerrainMap::load` in `hyunasf-assets` (which would also read every block at once).
    pub fn load(packs: &PackCollection, name: &str) -> Result<Self> {
        let name = name.trim().trim_matches(['/', '\\']).to_lowercase();
        let mut problems = Vec::new();
        let property = packs.read(&format!("{name}/mapproperty.txt")).ok().and_then(|bytes| MapProperty::parse(&bytes).map_err(|error| problems.push(format!("{name}/mapproperty.txt: {error}"))).ok());
        let data_directory = property.and_then(|property| property.parent_map_name).unwrap_or_else(|| name.clone());

        let setting_path = format!("{data_directory}/setting.txt");
        let setting_bytes = packs.read(&setting_path).with_context(|| format!("'{name}' bir harita değil ({setting_path} paketlerde yok)"))?;
        let setting = MapSetting::parse(&setting_bytes).map_err(|error| anyhow!("{setting_path}: {error}"))?;

        let texture_set_path = setting.texture_set_pack_path();
        let texture_set = match packs.read(&texture_set_path) {
            Ok(bytes) => TextureSet::parse(&bytes).map_err(|error| problems.push(format!("{texture_set_path}: {error}"))).ok(),
            Err(_) => {
                problems.push(format!("{texture_set_path}: doku seti yok"));
                None
            }
        };
        let environment_candidates = setting.environment_path_candidates(&data_directory);
        let environment = match environment_candidates.iter().find_map(|path| Some((path, packs.read(path).ok()?))) {
            Some((path, bytes)) => Environment::parse(&bytes).map_err(|error| problems.push(format!("{path}: {error}"))).ok(),
            None => {
                problems.push(format!("{}: ortam dosyası yok", environment_candidates.join(" | ")));
                None
            }
        };
        Ok(Self { name, data_directory, setting, texture_set, environment, problems })
    }

    /// Blocks along x and y.
    pub fn block_count(&self) -> (u16, u16) {
        (self.setting.block_count_x, self.setting.block_count_y)
    }

    /// Map position of the middle of the map.
    pub fn center(&self) -> MapPosition {
        MapPosition::new(f32::from(self.setting.block_count_x) * BLOCK_SIDE_LENGTH * 0.5, f32::from(self.setting.block_count_y) * BLOCK_SIDE_LENGTH * 0.5)
    }

    /// Name of a block in the resource cache (also its folder in the packs).
    pub fn block_resource_name(&self, block: BlockCoordinates) -> String {
        block_file_path(&self.data_directory, block.x, block.y, "").trim_end_matches('/').to_string()
    }
}

/// The light and fog an environment file describes, in the renderer's terms (its sky box: [`crate::sky_box`]).
pub struct EnvironmentView {
    /// The light of the ground and the buildings.
    pub light: DirectionalLight,
    /// The light of characters (and trees): the same sun with its own strength (`SetCharacterDirLight`).
    pub character_light: DirectionalLight,
    pub terrain_light: TerrainLight,
    /// Bark (trunks and branches): the sun with the strength of the client's tree pixel shader.
    pub bark_light: DirectionalLight,
    /// Fronds and leaves: the character light of the environment file as it is, colors and ambient; each tree
    /// multiplies its own material in.
    pub foliage_light: DirectionalLight,
    /// Color of the sun's glint on the glossy parts of characters.
    pub character_highlight_color: [f32; 3],
    /// The way the sun's light travels, as the shadow maps need it; `None` when nothing casts shadows (no
    /// environment, or its background light is off).
    pub light_travel: Option<Vec3>,
    pub fog: Option<Fog>,
    /// What the frame starts with: the fog's color, else the sky gradient's color at the horizon.
    pub clear_color: [f32; 4],
}

impl EnvironmentView {
    /// Background of maps without an environment.
    const DEFAULT_CLEAR_COLOR: [f32; 4] = [0.45, 0.6, 0.8, 1.0];
    /// The diffuse color of a character's material (`CActorInstance::m_dwMtrlColor`).
    const CHARACTER_MATERIAL_DIFFUSE: [f32; 4] = [1.0; 4];

    /// The old client's shaders stretch the sun's height before they light with it (`v3SunPosition.z * 1.5` in
    /// `CMapOutdoor::BeginRenderCharacterShadowToTexture`) and do not bring the direction back to unit length.
    const SUN_HEIGHT_STRETCH: f32 = 1.5;
    /// Buildings and other rigid objects (`ObjectsShadowMap.hlsl`, constants of `CMapOutdoor::RenderArea`): this
    /// much light everywhere, plus this share of material diffuse x light diffuse where the sun reaches.
    const OBJECT_AMBIENT: f32 = 0.7;
    const OBJECT_DIFFUSE_SHARE: f32 = 0.55;
    /// Characters (`ShadowMap.hlsl`, constants of `CActorInstance::OnRender`): the shader doubles its ambient
    /// constant of 0.4.
    const CHARACTER_AMBIENT: f32 = 0.4 * 2.0;
    const CHARACTER_DIFFUSE_SHARE: f32 = 0.6;
    /// How far the old client draws (`CPythonApplication::Process` sets view distance set 0 to this every frame).
    const VIEW_DISTANCE: f32 = 25_600.0;
    /// Where the fog of a "reserved" environment starts and ends, as shares of the view distance: for those the
    /// client replaces the file's own fog distances (`CPythonBackground::SetViewDistanceSet`,
    /// `SelectViewDistanceNum`).
    const RESERVED_FOG_NEAR_SHARE: f32 = 0.5;
    const RESERVED_FOG_FAR_SHARE: f32 = 0.7;
    /// Bark (`TreeShadowMap.hlsl`, constants of `CSpeedTreeWrapper::RenderBranches`): as buildings, with a weaker
    /// sun.
    const BARK_AMBIENT: f32 = 0.7;
    const BARK_DIFFUSE_SHARE: f32 = 0.4;
    /// The ground (`TerrainBase.hlsl`): brightness = power x 1.25 x (0.01 + 0.2 x (relief normal · sun)).
    const TERRAIN_BASE_INTENSITY: f32 = 0.01;
    const TERRAIN_DIFFUSE_INTENSITY: f32 = 0.2;
    const TERRAIN_POWER_FACTOR: f32 = 1.25;
    /// The ground's light power by what the name of the sky's front face contains, first match first
    /// (`CMapOutdoor::SkyUtil`), and the power of every other sky.
    const TERRAIN_POWER_BY_SKY: &'static [(&'static str, f32)] = &[
        ("environment01_front", 7.0),
        ("environment02_front", 5.0),
        ("environment03_front", 4.5),
        ("environment04_front", 7.0),
        ("environment05_front", 4.0),
        ("environment06_front", 8.0),
        ("environment07_front", 7.0),
        ("skyboxridack26", 4.0),
        ("environment09_front", 11.5),
        ("environment10_front", 7.5),
        ("environment11_front", 7.5),
        ("rain", 7.0),
        ("storm", 10.0),
    ];
    const DEFAULT_TERRAIN_POWER: f32 = 6.0;

    /// The ground's light power under the sky whose front face file is `front_face_file_name`.
    fn terrain_power(front_face_file_name: &str) -> f32 {
        Self::TERRAIN_POWER_BY_SKY.iter().find(|(pattern, _)| front_face_file_name.contains(pattern)).map_or(Self::DEFAULT_TERRAIN_POWER, |(_, power)| *power)
    }

    /// Follows the old client's shaders (its "dynamic light" drawing path, the one its players see), which light
    /// the ground, the objects and the characters each by their own formula; the constants above are theirs. The
    /// environment's direction is the way the light travels, already in drawn (world) axes. Every formula uses
    /// the direction of the background light, stretched and not of unit length.
    pub fn from_environment(environment: Option<&Environment>) -> Self {
        let Some(environment) = environment else {
            return Self { light: DirectionalLight::default(), character_light: DirectionalLight::default(), terrain_light: TerrainLight::default(), bark_light: DirectionalLight::default(), foliage_light: DirectionalLight::default(), character_highlight_color: [0.0; 3], light_travel: None, fog: None, clear_color: Self::DEFAULT_CLEAR_COLOR };
        };
        let rgb = |colour: [f32; 4]| [colour[0], colour[1], colour[2]];
        let material = &environment.material;
        let [sun_x, sun_y, sun_z] = environment.background_light.direction;
        let direction_to_light = -Vec3::new(sun_x, sun_y, sun_z * Self::SUN_HEIGHT_STRETCH);
        let surface_light = |light_source: &EnvironmentLight, material_diffuse: [f32; 4], ambient: f32, diffuse_share: f32| {
            let enabled = if light_source.enabled { 1.0 } else { 0.0 };
            DirectionalLight { direction_to_light, color: std::array::from_fn(|channel| material_diffuse[channel] * light_source.diffuse[channel] * diffuse_share * enabled), ambient_color: [ambient; 3] }
        };
        let light = surface_light(&environment.background_light, material.diffuse, Self::OBJECT_AMBIENT, Self::OBJECT_DIFFUSE_SHARE);
        // Characters replace the material's diffuse color with their own, white unless something tints them
        // (`CActorInstance::OnRender`).
        let character_light = surface_light(&environment.character_light, Self::CHARACTER_MATERIAL_DIFFUSE, Self::CHARACTER_AMBIENT, Self::CHARACTER_DIFFUSE_SHARE);
        let bark_light = surface_light(&environment.background_light, material.diffuse, Self::BARK_AMBIENT, Self::BARK_DIFFUSE_SHARE);
        // The SpeedTree vertex program gets the character light's colors untouched (`CMapOutdoor::OnBeginEnvironment`
        // → `CSpeedTreeForest::SetLight`); the direction is the same stretched sun as everywhere else.
        let foliage_light = DirectionalLight { direction_to_light, color: rgb(environment.character_light.diffuse), ambient_color: rgb(environment.character_light.ambient) };
        // The character shader multiplies the glint with a "material specular" constant its own drawing code never
        // sets; what it finds there is the map material's diffuse color the terrain and object passes left behind
        // (`MapOutdoorRenderHTP.cpp`, `MapOutdoorRender.cpp`: pixel shader constant 7).
        let character_highlight_color = if environment.background_light.enabled { rgb(material.diffuse) } else { [0.0; 3] };
        let terrain_light = TerrainLight {
            direction_to_light,
            base_intensity: Self::TERRAIN_BASE_INTENSITY,
            diffuse_intensity: Self::TERRAIN_DIFFUSE_INTENSITY,
            power: Self::terrain_power(&environment.sky_box.face_file_names[0].to_lowercase()) * Self::TERRAIN_POWER_FACTOR,
        };
        let light_travel = environment.background_light.enabled.then_some(-direction_to_light);
        let (fog_near_distance, fog_far_distance) = if environment.reserved { (Self::VIEW_DISTANCE * Self::RESERVED_FOG_NEAR_SHARE, Self::VIEW_DISTANCE * Self::RESERVED_FOG_FAR_SHARE) } else { (environment.fog.near_distance, environment.fog.far_distance) };
        let fog = (environment.fog.enabled && fog_far_distance > fog_near_distance).then(|| Fog { color: rgb(environment.fog.colour), near_distance: fog_near_distance, far_distance: fog_far_distance });
        // The gradient lists its bands from the zenith down; the upper bands end at the horizon.
        let gradient = &environment.sky_box.gradient;
        let horizon_band = usize::from(environment.sky_box.gradient_level_upper).clamp(1, gradient.len().max(1)) - 1;
        let background = fog.map(|fog| fog.color).or(gradient.get(horizon_band).map(|horizon| rgb(horizon.second)));
        let clear_color = background.map_or(Self::DEFAULT_CLEAR_COLOR, |color| [color[0], color[1], color[2], 1.0]);
        Self { light, character_light, terrain_light, bark_light, foliage_light, character_highlight_color, light_travel, fog, clear_color }
    }
}

/// What the block loader needs besides the block's own files; shared by every block of a scene.
pub struct TerrainBlockContext<'scene> {
    pub gpu: &'scene GpuHandle,
    pub factory: &'scene WorldResourceFactory,
    pub grid: &'scene GpuTerrainGrid,
    pub map: &'scene MapDescription,
}

/// One block of a map on the GPU.
pub struct LoadedTerrainBlock {
    pub coordinates: BlockCoordinates,
    pub patch: GpuTerrainPatch,
    /// `None` for blocks without water.
    pub water: Option<GpuWaterMesh>,
    /// The buildings standing on the block.
    pub objects: BlockObjects,
    /// Kept for height lookups (camera placement, walking).
    pub height_map: HeightMap,
    /// Where characters can not stand.
    pub attribute_map: AttributeMap,
    /// The ground textures and their normal maps, kept in use so the texture cache does not drop them while the
    /// block is alive.
    #[allow(dead_code, reason = "owning the textures is the point; nothing reads them back")]
    textures: Vec<Arc<GpuTexture>>,
    /// What could not be read, one sentence each.
    pub problems: Vec<String>,
}

impl LoadedTerrainBlock {
    /// Color of ground whose texture is missing.
    const MISSING_TEXTURE_COLOR: [u8; 4] = [128, 128, 128, 255];
    /// A normal map texel that points straight out of the ground: the relief of a missing normal map.
    const FLAT_NORMAL_COLOR: [u8; 4] = [128, 128, 255, 255];

    /// Reads the block's files from the packs and uploads its ground, masks, shadow and water.
    pub fn load(resources: &ResourceManager, block_context: &TerrainBlockContext<'_>, coordinates: BlockCoordinates) -> Result<Self> {
        let TerrainBlockContext { gpu, factory, grid, map } = *block_context;
        let mut problems = Vec::new();
        let mut read_file = |path: &str| resources.packs().read(path).ok();
        let Some(block) = TerrainBlock::load(&mut read_file, &map.data_directory, coordinates.x, coordinates.y, &mut problems) else {
            bail!("{}: blok yok ({})", map.block_resource_name(coordinates), problems.join("; "));
        };
        let label = map.block_resource_name(coordinates);
        let height_scale = map.setting.height_scale;

        // One layer per texture number the block paints with, in rising order (the client's drawing order).
        let texture_numbers = used_texture_numbers(&block.tile_map);
        let mut textures = Vec::with_capacity(texture_numbers.len());
        let mut normal_maps = Vec::with_capacity(texture_numbers.len());
        let mut transforms = Vec::with_capacity(texture_numbers.len());
        for texture_number in &texture_numbers {
            let set_texture = map.texture_set.as_ref().and_then(|set| set.texture(*texture_number));
            let texture = match set_texture.map(|set_texture| resources.texture(gpu, &set_texture.file_name)) {
                Some(Ok(texture)) => texture,
                unusable => {
                    problems.push(match unusable {
                        Some(Err(error)) => format!("{error:#}"),
                        _ => format!("doku setinde {texture_number} numaralı doku yok"),
                    });
                    resources.solid_color_texture(gpu, Self::MISSING_TEXTURE_COLOR)?
                }
            };
            // The relief that goes with the texture; ground without a texture is flat.
            normal_maps.push(match set_texture.map(|set_texture| resources.texture(gpu, &normal_map_path(&set_texture.file_name))) {
                Some(Ok(normal_map)) => normal_map,
                unusable => {
                    problems.extend(unusable.and_then(Result::err).map(|error| format!("{error:#}")));
                    resources.solid_color_texture(gpu, Self::FLAT_NORMAL_COLOR)?
                }
            });
            transforms.push(set_texture.map_or([0.0; 4], texture_transform));
            textures.push(texture);
        }
        let detail_normal_map = match resources.texture(gpu, DETAIL_NORMAL_MAP_PATH) {
            Ok(detail_normal_map) => detail_normal_map,
            Err(error) => {
                problems.push(format!("{error:#}"));
                resources.solid_color_texture(gpu, Self::FLAT_NORMAL_COLOR)?
            }
        };
        let alpha_masks: Vec<Vec<u8>> = texture_numbers.iter().map(|texture_number| block.tile_map.splat_alpha_texture(*texture_number)).collect();
        let layers: Vec<TerrainLayerDescription<'_>> = textures.iter().zip(&normal_maps).zip(&transforms).zip(&alpha_masks).map(|(((diffuse, normal_map), texture_transform), alpha_mask)| TerrainLayerDescription { diffuse, normal_map, texture_transform: *texture_transform, alpha_mask }).collect();

        let patch = factory.create_terrain_patch(
            gpu,
            &TerrainPatchDescription {
                label: &label,
                origin: coordinates.world_origin(),
                side_length: BLOCK_SIDE_LENGTH,
                grid,
                vertices: &terrain_vertices(&block.height_map, height_scale),
                layers: &layers,
                mask_side: ALPHA_TEXTURE_SIDE as u32,
                detail_normal_map: &detail_normal_map,
            },
        )?;
        textures.extend(normal_maps);
        textures.push(detail_normal_map);
        let (water_vertices, water_indices) = water_surface(&block.water_map, &block.height_map, height_scale);
        let water = (!water_indices.is_empty()).then(|| GpuWaterMesh::new(&gpu.device, &label, &water_vertices, &water_indices));
        let mut objects = BlockObjects::load(resources, gpu, factory, &block.area_data);
        problems.append(&mut objects.problems);
        Ok(Self { coordinates, patch, water, objects, height_map: block.height_map, attribute_map: block.attribute_map, textures, problems })
    }

    /// GPU memory of the block's own data (ground textures are shared and counted by the texture cache).
    pub fn memory_bytes(&self) -> u64 {
        self.patch.memory_bytes() + self.water.as_ref().map_or(0, GpuWaterMesh::memory_bytes)
    }

    pub fn layer_count(&self) -> usize {
        self.patch.layer_count()
    }

    /// Whether the ground at a position inside the block is closed to characters (walls, cliffs, deep water).
    pub fn is_blocked_at(&self, local: MapPosition) -> bool {
        self.attribute_at(local).is_some_and(AttributeFlags::is_blocked)
    }

    /// Whether nobody may fight at a position inside the block (`ATTRIBUTE_BANPK`).
    pub fn is_safe_zone_at(&self, local: MapPosition) -> bool {
        self.attribute_at(local).is_some_and(AttributeFlags::bans_player_killing)
    }

    /// Whether grass grows at a position inside the block (`ATTRIBUTE_GRASS`).
    pub fn has_grass_at(&self, local: MapPosition) -> bool {
        self.attribute_at(local).is_some_and(AttributeFlags::is_grass)
    }

    /// The attributes of the ground tile under a position inside the block.
    fn attribute_at(&self, local: MapPosition) -> Option<AttributeFlags> {
        let tile_size = BLOCK_SIDE_LENGTH / ATTRIBUTE_SIDE as f32;
        let tile = |coordinate: f32| ((coordinate / tile_size) as usize).min(ATTRIBUTE_SIDE - 1);
        self.attribute_map.attribute(tile(local.x), tile(local.y))
    }

    /// Ground height (world z) at a position inside the block.
    pub fn height_at(&self, local: MapPosition, height_scale: f32) -> Option<f32> {
        Some(self.height_map.sample_raw_height(local.x, local.y)? * height_scale)
    }
}

#[cfg(test)]
#[path = "../../../../tests/unit/client/app/map_loading.rs"]
mod tests;
