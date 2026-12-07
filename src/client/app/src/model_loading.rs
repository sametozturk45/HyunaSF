//! From a Granny model in the packs to something drawable. The meshes ([`ModelGeometry`]) and the textures are
//! shared through the [`ResourceManager`]; a [`LoadedModel`] is one use of them, with its own materials
//! ([`ModelMaterials`], which animated models use as well). Textures that are missing or can not be decoded are
//! replaced by a plain grey one and reported, so a model is always shown.

use std::collections::HashMap;
use std::ops::Range;
use std::sync::Arc;

use anyhow::{Result, bail};
use glam::{Mat4, Vec3};
use hyunasf_assets::formats::granny::model::{ModelMesh, StaticModel, texture_pack_path};
use hyunasf_assets::formats::motion::race_data::SkinReplacement;
use hyunasf_render::{AlphaMode, DrawList, GpuContext, GpuMesh, GpuTexture, MeshDraw, MeshMaterial, MeshVertex, Renderer};

use crate::resource_manager::ResourceManager;

/// Pack paths use forward slashes and lower case.
pub fn normalized_pack_path(path: &str) -> String {
    path.trim().replace('\\', "/").to_lowercase()
}

/// The mesh's vertex arrays woven into the renderer's vertex format. Granny keeps positions in the game's own
/// Z-up space and texture coordinates with V = 0 at the top, exactly what the renderer expects, so nothing is
/// converted.
pub fn mesh_vertices(mesh: &ModelMesh) -> Vec<MeshVertex> {
    mesh.positions.iter().enumerate().map(|(index, position)| MeshVertex { position: *position, normal: mesh.normals.get(index).copied().unwrap_or([0.0, 0.0, 1.0]), texture_coordinates: mesh.texture_coordinates.get(index).copied().unwrap_or([0.0, 0.0]) }).collect()
}

/// A run of a mesh's triangles that shares a texture.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GeometryPart {
    pub index_range: Range<u32>,
    /// Pack path of the diffuse texture, when the model names one.
    pub texture_path: Option<String>,
    /// The model's material has an opacity texture: the texture's alpha channel says what is visible.
    pub uses_opacity: bool,
}

impl GeometryPart {
    /// The part with its texture swapped as `replacements` say (`CGrannyModelInstance::SetMaterialImagePointer`:
    /// wherever the model uses a replacement's source, the target is drawn instead). Replacements apply in order,
    /// so a later one can replace the target of an earlier one, as in the client.
    pub fn with_replaced_texture(&self, replacements: &[SkinReplacement]) -> Self {
        let mut part = self.clone();
        for replacement in replacements {
            if part.texture_path.as_deref() == Some(normalized_pack_path(&replacement.source).as_str()) {
                part.texture_path = Some(normalized_pack_path(&replacement.target));
            }
        }
        part
    }

    /// The parts of `mesh`, one per triangle group; `pack_path` is the model's own path (textures named without a
    /// folder are looked up next to it).
    pub fn all_of_mesh(pack_path: &str, mesh: &ModelMesh) -> Vec<Self> {
        mesh.groups
            .iter()
            .map(|group| Self {
                index_range: group.first_index as u32..(group.first_index + group.index_count) as u32,
                texture_path: group.texture_file_name.as_deref().map(|name| texture_pack_path(pack_path, name)),
                uses_opacity: group.uses_opacity,
            })
            .collect()
    }
}

pub struct GeometryMesh {
    pub name: String,
    pub mesh: GpuMesh,
    pub parts: Vec<GeometryPart>,
    /// The game deforms this mesh with a skeleton (it is shown in its bind pose until animation exists).
    pub skinned: bool,
}

/// The meshes of one model file on the GPU; shared by every use of the model.
pub struct ModelGeometry {
    pub pack_path: String,
    pub meshes: Vec<GeometryMesh>,
    /// Smallest box around every vertex, in model space.
    pub bounds: (Vec3, Vec3),
    pub vertex_count: usize,
    pub triangle_count: usize,
}

impl ModelGeometry {
    /// Uploads the meshes of `model`, which was read from `pack_path`.
    pub fn upload(device: &wgpu::Device, pack_path: &str, model: &StaticModel) -> Result<Self> {
        let Some((minimum, maximum)) = model.bounds() else { bail!("'{pack_path}' içinde çizilebilir mesh yok (yalnızca animasyon ya da desteklenmeyen sıkıştırma olabilir)") };
        let meshes = model.meshes.iter().map(|mesh| GeometryMesh { name: mesh.name.clone(), mesh: GpuMesh::new(device, &mesh.name, &mesh_vertices(mesh), &mesh.indices), parts: GeometryPart::all_of_mesh(pack_path, mesh), skinned: mesh.skinned }).collect();
        Ok(Self { pack_path: pack_path.to_string(), meshes, bounds: (Vec3::from(minimum), Vec3::from(maximum)), vertex_count: model.vertex_count(), triangle_count: model.triangle_count() })
    }

    /// GPU memory of the vertex and index buffers.
    pub fn memory_bytes(&self) -> u64 {
        (self.vertex_count * size_of::<MeshVertex>() + self.triangle_count * 3 * size_of::<u32>()) as u64
    }

    pub fn skinned_mesh_count(&self) -> usize {
        self.meshes.iter().filter(|mesh| mesh.skinned).count()
    }
}

/// Alpha below this is not drawn on surfaces whose material has an opacity texture (fences, leaves, banners).
/// The old client alpha blends these surfaces; until the renderer has a sorted transparent pass they are cut out.
pub const OPACITY_CUTOUT_THRESHOLD: f32 = 0.5;

/// What makes two parts of a model share a material.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
struct MaterialKey<'path> {
    texture_path: Option<&'path str>,
    uses_opacity: bool,
}

impl MaterialKey<'_> {
    /// The plain colored material used wherever a texture is missing or unusable.
    const STAND_IN: Self = Self { texture_path: None, uses_opacity: false };
}

/// The materials of one use of a model: one per distinct (texture, alpha use) among the parts of its meshes. The
/// textures come from the [`ResourceManager`]'s cache; the materials (bind groups plus alpha mode) are this use's
/// own, so one use can switch its alpha mode without touching another.
pub struct ModelMaterials {
    pub materials: Vec<MeshMaterial>,
    /// For every mesh, for every part: position in [`materials`](Self::materials).
    part_materials: Vec<Vec<usize>>,
    /// Kept alive for the materials that sample them.
    textures: Vec<Arc<GpuTexture>>,
    /// Pack paths of the textures that were loaded.
    pub texture_paths: Vec<String>,
    /// Human readable notes about what could not be loaded.
    pub warnings: Vec<String>,
}

impl ModelMaterials {
    /// Color of surfaces without a usable texture.
    const MISSING_TEXTURE_COLOR: [u8; 4] = [190, 190, 190, 255];

    /// Gets the textures the parts name from `resources` and makes their materials. `parts_of_meshes` yields the
    /// parts of every mesh of the model, in mesh order.
    pub fn load<'parts>(resources: &ResourceManager, context: &GpuContext, renderer: &Renderer, parts_of_meshes: impl IntoIterator<Item = &'parts [GeometryPart]>) -> Result<Self> {
        let mut loaded = Self { materials: Vec::new(), part_materials: Vec::new(), textures: Vec::new(), texture_paths: Vec::new(), warnings: Vec::new() };
        // One material per distinct (texture, alpha use); a `None` texture is the stand-in for missing ones.
        let mut material_by_texture: HashMap<MaterialKey<'parts>, usize> = HashMap::new();
        for parts in parts_of_meshes {
            let mut materials_of_mesh = Vec::with_capacity(parts.len());
            for part in parts {
                let key = MaterialKey { texture_path: part.texture_path.as_deref(), uses_opacity: part.uses_opacity };
                let material_index = match material_by_texture.get(&key) {
                    Some(index) => *index,
                    None => {
                        let index = loaded.create_material(resources, context, renderer, &mut material_by_texture, key)?;
                        material_by_texture.insert(key, index);
                        index
                    }
                };
                materials_of_mesh.push(material_index);
            }
            loaded.part_materials.push(materials_of_mesh);
        }
        Ok(loaded)
    }

    /// The material for `key`; an unusable texture is reported and shares the stand-in material.
    fn create_material<'key>(&mut self, resources: &ResourceManager, context: &GpuContext, renderer: &Renderer, material_by_texture: &mut HashMap<MaterialKey<'key>, usize>, key: MaterialKey<'key>) -> Result<usize> {
        let texture = match key.texture_path.map(|path| resources.texture(context, path)) {
            Some(Ok(texture)) => {
                self.texture_paths.extend(key.texture_path.map(str::to_string));
                texture
            }
            unusable => {
                if let Some(Err(error)) = unusable {
                    self.warnings.push(format!("{error:#}"));
                }
                if let Some(index) = material_by_texture.get(&MaterialKey::STAND_IN) {
                    return Ok(*index);
                }
                let stand_in = resources.solid_color_texture(context, Self::MISSING_TEXTURE_COLOR)?;
                let index = self.push_material(context, renderer, stand_in, AlphaMode::Opaque);
                material_by_texture.insert(MaterialKey::STAND_IN, index);
                return Ok(index);
            }
        };
        let alpha_mode = if key.uses_opacity { AlphaMode::Cutout { threshold: OPACITY_CUTOUT_THRESHOLD } } else { AlphaMode::Opaque };
        Ok(self.push_material(context, renderer, texture, alpha_mode))
    }

    fn push_material(&mut self, context: &GpuContext, renderer: &Renderer, texture: Arc<GpuTexture>, alpha_mode: AlphaMode) -> usize {
        self.materials.push(renderer.create_material(context, &texture, alpha_mode));
        self.textures.push(texture);
        self.materials.len() - 1
    }

    /// Switches every material between opaque and alpha cutout drawing.
    pub fn set_alpha_mode(&mut self, alpha_mode: AlphaMode) {
        set_alpha_mode_of_all(&mut self.materials, alpha_mode);
    }

    /// The materials of the parts of mesh number `mesh_index`, in part order (empty for a mesh the model does not
    /// have).
    pub fn of_mesh(&self, mesh_index: usize) -> impl Iterator<Item = &MeshMaterial> {
        materials_of_mesh(&self.materials, &self.part_materials, mesh_index)
    }
}

fn set_alpha_mode_of_all(materials: &mut [MeshMaterial], alpha_mode: AlphaMode) {
    for material in materials {
        material.alpha_mode = alpha_mode;
    }
}

fn materials_of_mesh<'materials>(materials: &'materials [MeshMaterial], part_materials: &'materials [Vec<usize>], mesh_index: usize) -> impl Iterator<Item = &'materials MeshMaterial> {
    part_materials.get(mesh_index).into_iter().flatten().map(|material_index| &materials[*material_index])
}

/// One model ready to draw: shared geometry plus this use's materials.
pub struct LoadedModel {
    pub geometry: Arc<ModelGeometry>,
    pub materials: Vec<MeshMaterial>,
    /// For every mesh, for every part: position in [`materials`](Self::materials).
    part_materials: Vec<Vec<usize>>,
    /// Kept alive for the materials that sample them.
    #[allow(dead_code, reason = "owning the textures is the point; nothing reads them back")]
    textures: Vec<Arc<GpuTexture>>,
    /// Pack paths of the textures that were loaded.
    pub texture_paths: Vec<String>,
    /// Human readable notes about what could not be loaded.
    pub warnings: Vec<String>,
}

impl LoadedModel {
    /// A small fixed cost: the model's own data is a handful of bind groups; geometry and textures are shared and
    /// counted by their own caches.
    pub const CACHE_COST_BYTES: u64 = 4096;

    /// Gets the model at `pack_path` (a `.gr2` file) and the textures it names from `resources`.
    pub fn load(resources: &ResourceManager, pack_path: &str, context: &GpuContext, renderer: &Renderer) -> Result<Self> {
        let geometry = resources.model_geometry(context, pack_path)?;
        let ModelMaterials { materials, part_materials, textures, texture_paths, warnings } = ModelMaterials::load(resources, context, renderer, geometry.meshes.iter().map(|mesh| mesh.parts.as_slice()))?;
        Ok(Self { geometry, materials, part_materials, textures, texture_paths, warnings })
    }

    /// Switches every material between opaque and alpha cutout drawing.
    pub fn set_alpha_mode(&mut self, alpha_mode: AlphaMode) {
        set_alpha_mode_of_all(&mut self.materials, alpha_mode);
    }

    /// Adds the whole model to `draw_list` at the place `model_matrix` puts it.
    pub fn draw<'model>(&'model self, draw_list: &mut DrawList<'model>, model_matrix: Mat4) {
        for (mesh_index, mesh) in self.geometry.meshes.iter().enumerate() {
            for (part, material) in mesh.parts.iter().zip(materials_of_mesh(&self.materials, &self.part_materials, mesh_index)) {
                draw_list.draw_mesh(MeshDraw { mesh: &mesh.mesh, index_range: part.index_range.clone(), material, model_matrix, tint: MeshDraw::UNTINTED });
            }
        }
    }
}

#[cfg(test)]
#[path = "../../../../tests/unit/client/app/model_loading.rs"]
mod tests;
