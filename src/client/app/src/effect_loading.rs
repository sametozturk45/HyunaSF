//! Effects ready to draw: a parsed `.mse` script with the materials of its particle textures, and the step from
//! what a playing [`EffectInstance`] shows to the renderer's particle draws. The simulation itself is pure and
//! lives in [`particle_effect`](crate::game::particle_effect); this is its GPU side.

use std::collections::HashMap;
use std::sync::Arc;

use anyhow::{Context, Result};
use glam::Mat4;
use hyunasf_assets::formats::effect::effect_data::EffectData;
use hyunasf_assets::formats::effect::effect_mesh::EffectMeshFile;
use hyunasf_assets::formats::latin1::decode_latin1;
use hyunasf_render::{AlphaMode, CameraAxes, DrawList, EffectCorner, EffectTriangles, GpuHandle, GpuTexture, MeshMaterial, ParticleBlend, ParticleColorOperation, ParticleDraw, ParticleFacing, ParticleQuad, WorldResourceFactory};

use crate::game::effect_mesh_animation::{mesh_color, mesh_end_seconds, mesh_turn, shown_mesh_frame, shown_picture};
use crate::game::particle_effect::{BillboardType, EffectInstance, ParticleBatch};
use crate::model_loading::normalized_pack_path;
use crate::resource_manager::ResourceManager;

/// Ending of a picture that is a list of the pictures an animation goes through.
const PICTURE_LIST_ENDING: &str = ".ifl";

/// The file of one mesh element and the pictures of its sub meshes, in the order they are shown.
struct LoadedEffectMesh {
    file: EffectMeshFile,
    pictures: Vec<Vec<String>>,
}

/// One effect script and what drawing it needs. Shared by every instance playing it.
pub struct LoadedEffect {
    /// Normalised pack path of the `.mse` file.
    pub pack_path: String,
    pub data: Arc<EffectData>,
    /// The material of every particle texture that could be loaded, by the path the script names it with.
    materials: HashMap<String, MeshMaterial>,
    /// One per mesh element of the script, `None` for one that could not be loaded.
    meshes: Vec<Option<LoadedEffectMesh>>,
    /// Seconds after its beginning at which the last mesh is over.
    meshes_end_at: f32,
    /// Kept alive for the materials that sample them.
    #[allow(dead_code, reason = "owning the textures is the point; nothing reads them back")]
    textures: Vec<Arc<GpuTexture>>,
    /// Human readable notes about what could not be loaded (missing textures, unreadable elements).
    pub warnings: Vec<String>,
}

impl LoadedEffect {
    /// Reads the effect at `pack_path` (a `.mse` file) with its meshes and gets its textures from `resources`. A
    /// missing texture or mesh is a warning: what needs it is not drawn.
    pub fn load(resources: &ResourceManager, gpu: &GpuHandle, factory: &WorldResourceFactory, pack_path: &str) -> Result<Self> {
        let pack_path = normalized_pack_path(pack_path);
        let bytes = resources.packs().read(&pack_path).with_context(|| format!("efekt bulunamadı: {pack_path}"))?;
        let data = EffectData::parse(&bytes, &pack_path).with_context(|| format!("efekt okunamadı: {pack_path}"))?;
        let mut warnings: Vec<String> = data.unreadable_elements.iter().map(|reason| format!("efekt öğesi okunamadı: {reason}")).collect();
        let mut materials = HashMap::new();
        let mut textures = Vec::new();
        let meshes: Vec<Option<LoadedEffectMesh>> = data.meshes.iter().map(|mesh| LoadedEffectMesh::load(resources, &mesh.mesh_file).map_err(|error| warnings.push(format!("{error:#}"))).ok()).collect();
        let mesh_pictures = meshes.iter().flatten().flat_map(|mesh| mesh.pictures.iter().flatten());
        for texture_path in data.particles.iter().flat_map(|system| &system.particle.texture_files).chain(mesh_pictures) {
            if materials.contains_key(texture_path) {
                continue;
            }
            match resources.texture(gpu, texture_path) {
                Ok(texture) => {
                    materials.insert(texture_path.clone(), factory.create_material(gpu, &texture, AlphaMode::Opaque));
                    textures.push(texture);
                }
                Err(error) => warnings.push(format!("efekt dokusu yüklenemedi: {texture_path} ({error:#})")),
            }
        }
        let mesh_ends = data.meshes.iter().zip(&meshes).filter_map(|(mesh, loaded)| loaded.as_ref().map(|loaded| mesh_end_seconds(mesh, loaded.file.frame_count, loaded.pictures.iter().map(Vec::len))));
        let meshes_end_at = mesh_ends.fold(0.0, f32::max);
        Ok(Self { pack_path, data: Arc::new(data), materials, meshes, meshes_end_at, textures, warnings })
    }

    /// A new instance playing this effect from its beginning; `seed` decides its random choices.
    pub fn start(&self, seed: u64) -> EffectInstance {
        EffectInstance::new(Arc::clone(&self.data), seed).with_meshes_until(self.meshes_end_at)
    }

    /// Memory of the frames of its meshes; its textures are counted where they are kept.
    pub fn mesh_memory_bytes(&self) -> u64 {
        self.meshes.iter().flatten().flat_map(|mesh| &mesh.file.sub_meshes).flat_map(|sub_mesh| &sub_mesh.frames).map(|frame| size_of_val(frame.corners.as_slice()) as u64).sum()
    }

    /// Adds what `instance` (an instance of this effect) shows at its last step to `draw_list`: the particles, then
    /// the meshes over them (`CEffectInstance::OnRender`).
    pub fn draw<'effect>(&'effect self, instance: &EffectInstance, camera: &CameraAxes, draw_list: &mut DrawList<'effect>) {
        for batch in instance.particle_batches() {
            if let Some(material) = self.materials.get(batch.texture_path) {
                draw_list.draw_particles(particle_draw(material, &batch));
            }
        }
        if instance.shows_meshes() {
            self.draw_meshes(instance.age_seconds(), instance.origin(), camera, draw_list);
        }
    }

    /// Adds the meshes of the effect as they are `effect_seconds` after it began; `origin` takes the effect's space to
    /// drawn space.
    fn draw_meshes<'effect>(&'effect self, effect_seconds: f32, origin: Mat4, camera: &CameraAxes, draw_list: &mut DrawList<'effect>) {
        for (mesh, loaded) in self.data.meshes.iter().zip(&self.meshes) {
            let Some(loaded) = loaded else { continue };
            let Some(shown) = shown_mesh_frame(mesh, loaded.file.frame_count, effect_seconds) else { continue };
            for ((style, sub_mesh), pictures) in mesh.elements.iter().zip(&loaded.file.sub_meshes).zip(&loaded.pictures) {
                let material = shown_picture(style, pictures.len(), &shown).and_then(|index| self.materials.get(&pictures[index]));
                let (Some(material), Some(frame)) = (material, sub_mesh.frames.get(shown.frame_index)) else { continue };
                let to_drawn_space = origin * Mat4::from_translation(shown.position) * Mat4::from_mat3(mesh_turn(style.billboard_type, mesh, &shown, camera));
                let corners = frame.corners.iter().map(|corner| EffectCorner { position: to_drawn_space.transform_point3(corner.position.into()), texture_coordinates: corner.texture_coordinates }).collect();
                draw_list.draw_particles(ParticleDraw {
                    material,
                    blend: if style.blending_enabled { ParticleBlend::from_direct3d(style.blending_source, style.blending_destination) } else { ParticleBlend::OPAQUE },
                    color_operation: ParticleColorOperation::from_direct3d(style.color_operation),
                    facing: ParticleFacing::default(),
                    stretched: false,
                    quads: Vec::new(),
                    triangles: EffectTriangles { corners, color: mesh_color(style, frame.visibility, &shown) },
                });
            }
        }
    }
}

/// The effects that were needed so far, by the file they were asked for with, each loaded once.
#[derive(Default)]
pub struct EffectLibrary {
    /// `None` for an effect that could not be loaded.
    effects: HashMap<Arc<str>, Option<LoadedEffect>>,
}

impl EffectLibrary {
    /// The effect in `effect_file`, loaded now if it is needed for the first time. Why it can not be loaded is added to
    /// `problems` that once.
    pub fn load(&mut self, resources: &ResourceManager, gpu: &GpuHandle, factory: &WorldResourceFactory, effect_file: &str, problems: &mut Vec<String>) -> Option<&LoadedEffect> {
        if !self.effects.contains_key(effect_file) {
            let loaded = LoadedEffect::load(resources, gpu, factory, effect_file).map_err(|error| problems.push(format!("{error:#}"))).ok();
            self.effects.insert(effect_file.into(), loaded);
        }
        self.get(effect_file)
    }

    /// The effect in `effect_file` if it is loaded.
    pub fn get(&self, effect_file: &str) -> Option<&LoadedEffect> {
        self.effects.get(effect_file)?.as_ref()
    }
}

impl LoadedEffectMesh {
    fn load(resources: &ResourceManager, mesh_file: &str) -> Result<Self> {
        let read = |path: &str| resources.packs().read(&normalized_pack_path(path)).with_context(|| format!("efekt parçası bulunamadı: {path}"));
        let file = EffectMeshFile::parse(&read(mesh_file)?).with_context(|| format!("efekt parçası okunamadı: {mesh_file}"))?;
        let pictures = file.sub_meshes.iter().map(|sub_mesh| pictures_of(&sub_mesh.picture_file, read)).collect::<Result<_>>()?;
        Ok(Self { file, pictures })
    }
}

/// The pictures a sub mesh goes through: the one it names, or those of the list it names, which lie beside the list.
fn pictures_of(picture_file: &str, read: impl Fn(&str) -> Result<Vec<u8>>) -> Result<Vec<String>> {
    let picture_file = normalized_pack_path(picture_file);
    if !picture_file.ends_with(PICTURE_LIST_ENDING) {
        return Ok(vec![picture_file]);
    }
    let folder = picture_file.rfind('/').map_or("", |slash| &picture_file[..=slash]);
    Ok(decode_latin1(&read(&picture_file)?).lines().map(str::trim).filter(|line| !line.is_empty()).map(|name| normalized_pack_path(&format!("{folder}{name}"))).collect())
}

/// How the renderer turns the quads of a billboard type.
pub fn particle_facing(billboard_type: BillboardType) -> ParticleFacing {
    match billboard_type {
        BillboardType::None | BillboardType::AllAxes => ParticleFacing::Camera,
        BillboardType::AroundVertical => ParticleFacing::AroundVertical,
        BillboardType::Lying => ParticleFacing::Lying,
        BillboardType::TwoFaces => ParticleFacing::TwoFaces,
        BillboardType::ThreeFaces => ParticleFacing::ThreeFaces,
    }
}

/// The renderer's draw of one batch of a playing effect, with `material` as its texture.
pub fn particle_draw<'material>(material: &'material MeshMaterial, batch: &ParticleBatch<'_>) -> ParticleDraw<'material> {
    ParticleDraw {
        material,
        blend: ParticleBlend::from_direct3d(batch.blending_source, batch.blending_destination),
        color_operation: ParticleColorOperation::from_direct3d(batch.color_operation),
        facing: particle_facing(batch.billboard_type),
        stretched: batch.stretched,
        quads: batch.particles.iter().map(|particle| ParticleQuad { position: particle.position, half_size: particle.half_size.to_array(), rotation_degrees: particle.rotation_degrees, color: particle.color, movement: particle.movement }).collect(),
        triangles: EffectTriangles::default(),
    }
}
