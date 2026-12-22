//! Trees ready to draw: a SpeedTree `.spt` file grown into a mesh (bark, fronds, leaf cards), uploaded once, with
//! its two textures. Every place the tree stands on a map shares it.
//!
//! The old client hands the file to its tree library with the defaults (`CSpeedTreeForest::GetMainTree` →
//! `CSpeedTreeWrapper::LoadTree(name, data, size)`): the size is the file's own, not the placed object's
//! `TreeSize`, and the tree is always drawn at its most detailed level.

use std::ops::Range;
use std::sync::Arc;

use anyhow::{Context, Result};
use hyunasf_assets::formats::object::speed_tree::{SpeedTree, TreeMaterial};
use hyunasf_assets::formats::object::speed_tree_geometry::{GenerationOptions, LeafCard, TreeGeometry, TreeMesh, TreeTexturePaths};
use hyunasf_assets::formats::object::speed_tree_parameters::SpeedTreeParameters;
use hyunasf_render::{AlphaMode, DrawList, GpuHandle, GpuTexture, GpuTreeInstances, GpuTreeMesh, MeshMaterial, TREE_ALPHA_REFERENCE, TreeDraw, TreeSurface, TreeVertex, WorldResourceFactory};

use crate::resource_manager::ResourceManager;

/// The corners of a leaf card in the order [`LeafCard::texture_coordinates`] lists them, as (right, up) fractions:
/// top left, top right, bottom right, bottom left.
const CARD_CORNERS: [[f32; 2]; 4] = [[0.0, 1.0], [1.0, 1.0], [1.0, 0.0], [0.0, 0.0]];
/// The two triangles of a card over those corners.
const CARD_TRIANGLES: [u32; 6] = [0, 3, 2, 0, 2, 1];

/// A tree as one vertex and index list: bark, fronds and leaves follow each other in the index list.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct TreeMeshData {
    pub vertices: Vec<TreeVertex>,
    pub indices: Vec<u32>,
    pub bark_indices: Range<u32>,
    pub frond_indices: Range<u32>,
    pub leaf_indices: Range<u32>,
}

impl TreeMeshData {
    /// The most detailed level of everything `geometry` has.
    pub fn from_geometry(geometry: &TreeGeometry) -> Self {
        let mut data = Self::default();
        data.bark_indices = data.append_mesh(&geometry.branches);
        data.frond_indices = data.append_mesh(&geometry.fronds);
        let leaf_start = data.indices.len() as u32;
        if let Some(most_detailed) = geometry.leaf_levels_of_detail.first() {
            for leaf in most_detailed.leaf_indices.iter().filter_map(|index| geometry.leaves.get(*index as usize)) {
                data.append_leaf_card(leaf, most_detailed.size_scale);
            }
        }
        data.leaf_indices = leaf_start..data.indices.len() as u32;
        data
    }

    /// Adds the most detailed level of a branch or frond mesh; returns where its indices are.
    fn append_mesh(&mut self, mesh: &TreeMesh) -> Range<u32> {
        let (first_vertex, first_index) = (self.vertices.len() as u32, self.indices.len() as u32);
        self.vertices.extend(mesh.vertices.iter().map(|vertex| TreeVertex { position: vertex.position, normal: vertex.normal, texture_coordinates: vertex.texture_coordinate, wind: [f32::from(vertex.wind_matrix_index), vertex.wind_weight], card_offset: [0.0; 2] }));
        self.indices.extend(mesh.indices_of_level(0).iter().map(|index| first_vertex + index));
        first_index..self.indices.len() as u32
    }

    /// Adds a leaf as four corners on the leaf's own point; the vertex shader spreads them toward the camera's
    /// right and up (what [`LeafCard::corners`] does for a known camera).
    fn append_leaf_card(&mut self, leaf: &LeafCard, size_scale: f32) {
        let first_vertex = self.vertices.len() as u32;
        let (width, height) = (leaf.size[0] * size_scale, leaf.size[1] * size_scale);
        for (corner, texture_coordinates) in CARD_CORNERS.iter().zip(leaf.texture_coordinates) {
            let card_offset = [(corner[0] - leaf.origin[0]) * width, (corner[1] - leaf.origin[1]) * height];
            self.vertices.push(TreeVertex { position: leaf.center, normal: leaf.normal, texture_coordinates, wind: [f32::from(leaf.wind_matrix_index), leaf.wind_weight], card_offset });
        }
        self.indices.extend(CARD_TRIANGLES.map(|corner| first_vertex + corner));
    }
}

/// One textured part of a tree.
struct TreePart {
    index_range: Range<u32>,
    material: MeshMaterial,
    surface: TreeSurface,
    /// Kept alive for the material that samples it.
    #[allow(dead_code, reason = "owning the texture is the point; nothing reads it back")]
    texture: Arc<GpuTexture>,
}

/// One kind of tree ready to draw.
pub struct LoadedTree {
    mesh: GpuTreeMesh,
    parts: Vec<TreePart>,
    /// The file's branch material. The old client lights fronds and leaves with the branch material too (its
    /// `SetShaderConstants` is only ever called with it).
    material: TreeMaterial,
    /// Human readable notes about what could not be loaded.
    pub warnings: Vec<String>,
}

impl LoadedTree {
    /// Reads the `.spt` file at `pack_path`, grows its tree and gets its textures from `resources`.
    pub fn load(resources: &ResourceManager, pack_path: &str, gpu: &GpuHandle, factory: &WorldResourceFactory) -> Result<Self> {
        let bytes = resources.packs().read(pack_path).with_context(|| format!("'{pack_path}' paketlerden okunamadı"))?;
        let tree = SpeedTree::parse(&bytes).with_context(|| format!("'{pack_path}' SpeedTree dosyası olarak çözülemedi"))?;
        let parameters = SpeedTreeParameters::from_tree(&tree).with_context(|| format!("'{pack_path}' ağacının parametreleri eksik"))?;
        let data = TreeMeshData::from_geometry(&TreeGeometry::generate(&parameters, &GenerationOptions::default()));
        let textures = TreeTexturePaths::resolve(pack_path, &tree);
        let mesh = GpuTreeMesh::new(&gpu.device, pack_path, &data.vertices, &data.indices);

        let mut parts = Vec::new();
        let mut warnings = Vec::new();
        // Fronds and leaves are both cut from the composite atlas.
        let wanted = [(data.bark_indices, &textures.branch, TreeSurface::Bark), (data.frond_indices, &textures.composite, TreeSurface::Foliage), (data.leaf_indices, &textures.composite, TreeSurface::Foliage)];
        for (index_range, texture_path, surface) in wanted {
            if index_range.is_empty() {
                continue;
            }
            let Some(texture_path) = texture_path else {
                warnings.push(format!("'{pack_path}': {surface:?} parçasının dokusu dosyada yazmıyor, parça çizilmiyor"));
                continue;
            };
            match resources.texture(gpu, texture_path) {
                // The alpha mode of a tree material is not looked at; the tree pass always cuts out.
                Ok(texture) => parts.push(TreePart { index_range, material: factory.create_material(gpu, &texture, AlphaMode::Cutout { threshold: TREE_ALPHA_REFERENCE }), surface, texture }),
                Err(error) => warnings.push(format!("'{pack_path}': {error:#}")),
            }
        }
        Ok(Self { mesh, parts, material: tree.branch_material().unwrap_or_default(), warnings })
    }

    /// GPU memory of the tree's own mesh (its textures are counted by the texture cache).
    pub fn memory_bytes(&self) -> u64 {
        self.mesh.memory_bytes()
    }

    /// Adds the tree to `draw_list` once for every place in `instances`.
    pub fn draw<'tree>(&'tree self, draw_list: &mut DrawList<'tree>, instances: &'tree GpuTreeInstances) {
        for part in &self.parts {
            draw_list.draw_tree(TreeDraw {
                mesh: &self.mesh,
                index_range: part.index_range.clone(),
                material: &part.material,
                instances,
                surface: part.surface,
                material_diffuse: self.material.diffuse,
                material_ambient: self.material.ambient,
                alpha_reference: TREE_ALPHA_REFERENCE,
            });
        }
    }
}

#[cfg(test)]
#[path = "../../../../tests/unit/client/app/tree_loading.rs"]
mod tests;
