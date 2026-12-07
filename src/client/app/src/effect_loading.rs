//! Effects ready to draw: a parsed `.mse` script with the materials of its particle textures, and the step from
//! what a playing [`EffectInstance`] shows to the renderer's particle draws. The simulation itself is pure and
//! lives in [`particle_effect`](crate::game::particle_effect); this is its GPU side.

use std::collections::HashMap;
use std::sync::Arc;

use anyhow::{Context, Result};
use hyunasf_assets::formats::effect::effect_data::EffectData;
use hyunasf_render::{AlphaMode, DrawList, GpuContext, GpuTexture, MeshMaterial, ParticleBlend, ParticleColorOperation, ParticleDraw, ParticleFacing, ParticleQuad, Renderer};

use crate::game::particle_effect::{BillboardType, EffectInstance, ParticleBatch};
use crate::model_loading::normalized_pack_path;
use crate::resource_manager::ResourceManager;

/// One effect script and what drawing it needs. Shared by every instance playing it.
pub struct LoadedEffect {
    /// Normalised pack path of the `.mse` file.
    pub pack_path: String,
    pub data: Arc<EffectData>,
    /// The material of every particle texture that could be loaded, by the path the script names it with.
    materials: HashMap<String, MeshMaterial>,
    /// Kept alive for the materials that sample them.
    #[allow(dead_code, reason = "owning the textures is the point; nothing reads them back")]
    textures: Vec<Arc<GpuTexture>>,
    /// Human readable notes about what could not be loaded (missing textures, unreadable elements).
    pub warnings: Vec<String>,
}

impl LoadedEffect {
    /// Reads the effect at `pack_path` (a `.mse` file) and gets its particle textures from `resources`. A missing
    /// texture is a warning: its particles are not drawn.
    pub fn load(resources: &ResourceManager, context: &GpuContext, renderer: &Renderer, pack_path: &str) -> Result<Self> {
        let pack_path = normalized_pack_path(pack_path);
        let bytes = resources.packs().read(&pack_path).with_context(|| format!("efekt bulunamadı: {pack_path}"))?;
        let data = EffectData::parse(&bytes, &pack_path).with_context(|| format!("efekt okunamadı: {pack_path}"))?;
        let mut warnings: Vec<String> = data.unreadable_elements.iter().map(|reason| format!("efekt öğesi okunamadı: {reason}")).collect();
        let mut materials = HashMap::new();
        let mut textures = Vec::new();
        for texture_path in data.particles.iter().flat_map(|system| &system.particle.texture_files) {
            if materials.contains_key(texture_path) {
                continue;
            }
            match resources.texture(context, texture_path) {
                Ok(texture) => {
                    materials.insert(texture_path.clone(), renderer.create_material(context, &texture, AlphaMode::Opaque));
                    textures.push(texture);
                }
                Err(error) => warnings.push(format!("efekt dokusu yüklenemedi: {texture_path} ({error:#})")),
            }
        }
        Ok(Self { pack_path, data: Arc::new(data), materials, textures, warnings })
    }

    /// A new instance playing this effect from its beginning; `seed` decides its random choices.
    pub fn start(&self, seed: u64) -> EffectInstance {
        EffectInstance::new(Arc::clone(&self.data), seed)
    }

    /// Adds what `instance` (an instance of this effect) shows at its last step to `draw_list`.
    pub fn draw<'effect>(&'effect self, instance: &EffectInstance, draw_list: &mut DrawList<'effect>) {
        for batch in instance.particle_batches() {
            if let Some(material) = self.materials.get(batch.texture_path) {
                draw_list.draw_particles(particle_draw(material, &batch));
            }
        }
    }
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
    }
}
