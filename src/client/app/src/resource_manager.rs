//! The client's resource manager: pack path in, shared GPU resource out. It joins the three layers below it (the
//! packs and decoders of `hyunasf-assets`, the pure [`ResourceCache`], the GPU types of `hyunasf-render`) so that
//! nothing above it reads a pack or uploads a texture on its own. Two models naming the same texture, or the same
//! building placed a hundred times on a map, share one copy.

use std::sync::{Arc, OnceLock};

use anyhow::{Context, Result};
use hyunasf_assets::client_pack::PackCollection;
use hyunasf_assets::block_compressed_image::{self, BlockCompressedImage};
use hyunasf_assets::decoded_image::DecodedImage;
use hyunasf_assets::formats::granny::animation::Animation;
use hyunasf_assets::formats::granny::model::StaticModel;
use hyunasf_assets::formats::object::attribute_data::AttributeData;
use hyunasf_render::{BlockCompression, GpuContext, GpuHandle, GpuTexture, MipMapping, Renderer, WorldResourceFactory};

use crate::animated_model::AnimationClip;
use crate::interface_pictures::{InterfaceSheet, LoadedInterfacePicture, PictureLocation};
use crate::map_coordinates::BlockCoordinates;
use crate::map_loading::{LoadedTerrainBlock, TerrainBlockContext};
use crate::effect_loading::LoadedEffect;
use crate::model_loading::{LoadedModel, ModelGeometry, normalized_pack_path};
use crate::property_catalog::PropertyCatalog;
use crate::resource_cache::{CacheStatistics, ResourceCache};
use crate::skinned_model::SkinnedModelGeometry;
use crate::tree_loading::LoadedTree;

/// Byte budgets of the caches; unused resources beyond them are dropped, least recently used first.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ResourceBudgets {
    pub texture_bytes: u64,
    pub model_geometry_bytes: u64,
    /// Terrain blocks: vertices, alpha masks, shadow and water of each (about 1 MiB per block).
    pub terrain_block_bytes: u64,
    /// Models ready to draw (materials over shared geometry); each counts a small fixed cost.
    pub loaded_model_bytes: u64,
}

impl Default for ResourceBudgets {
    /// Generous for a 2004 game's assets on a current GPU; to be tuned once whole maps are loaded.
    fn default() -> Self {
        Self { texture_bytes: 1024 * 1024 * 1024, model_geometry_bytes: 512 * 1024 * 1024, terrain_block_bytes: 128 * 1024 * 1024, loaded_model_bytes: 16 * 1024 * 1024 }
    }
}

pub struct ResourceManager {
    packs: PackCollection,
    textures: ResourceCache<GpuTexture>,
    model_geometries: ResourceCache<ModelGeometry>,
    terrain_blocks: ResourceCache<LoadedTerrainBlock>,
    loaded_models: ResourceCache<LoadedModel>,
    /// Models uploaded for skeletal animation (characters, monsters, NPCs and what they wear and hold).
    skinned_model_geometries: ResourceCache<SkinnedModelGeometry>,
    animation_clips: ResourceCache<AnimationClip>,
    /// Trees grown from their `.spt` files, one per kind.
    loaded_trees: ResourceCache<LoadedTree>,
    /// The effects placed on maps, one per script.
    loaded_effects: ResourceCache<LoadedEffect>,
    /// Image files uploaded for the interface, shared by every picture cut from them.
    interface_sheets: ResourceCache<InterfaceSheet>,
    /// Where each interface picture is on its sheet; a few dozen bytes each.
    interface_pictures: ResourceCache<LoadedInterfacePicture>,
    /// The collision and height data of building models (`.mdatr`); a model without such a file has empty data.
    attribute_data: ResourceCache<AttributeData>,
    /// Read from the packs on first use; maps without placed objects never pay for it.
    property_catalog: OnceLock<PropertyCatalog>,
}

impl ResourceManager {
    /// Budget of the skinned model geometry cache. A character model is 50 - 250 KiB of vertices; this holds every
    /// character and monster of a busy map many times over. (Fixed for now: [`ResourceBudgets`] is built by name
    /// in several places.)
    const SKINNED_MODEL_GEOMETRY_BYTES: u64 = 256 * 1024 * 1024;
    /// Budget of the animation cache. A motion is 10 - 100 KiB of curve data.
    const ANIMATION_CLIP_BYTES: u64 = 128 * 1024 * 1024;
    /// Budget of the tree cache. A grown tree is 100 - 500 KiB of vertices; a map uses a few dozen kinds.
    const LOADED_TREE_BYTES: u64 = 128 * 1024 * 1024;
    /// Budget and per entry cost of the effect cache: a script is a few KiB and the frames of its meshes come on top; its
    /// textures are counted by the texture cache.
    const LOADED_EFFECT_BYTES: u64 = 32 * 1024 * 1024;
    const LOADED_EFFECT_COST_BYTES: u64 = 4 * 1024;
    /// Budget of the interface's image files. An icon is 4 - 16 KiB, a window sheet up to 1 MiB.
    const INTERFACE_SHEET_BYTES: u64 = 128 * 1024 * 1024;
    /// Budget and per entry cost of the interface picture cache (entries only point into sheets).
    const INTERFACE_PICTURE_BYTES: u64 = 4 * 1024 * 1024;
    const INTERFACE_PICTURE_COST_BYTES: u64 = 64;
    /// Budget of the attribute data cache. A file is a few KiB of shapes and triangles; the packs hold 2 888.
    const ATTRIBUTE_DATA_BYTES: u64 = 64 * 1024 * 1024;

    pub fn new(packs: PackCollection, budgets: ResourceBudgets) -> Self {
        Self {
            packs,
            textures: ResourceCache::new(budgets.texture_bytes),
            model_geometries: ResourceCache::new(budgets.model_geometry_bytes),
            terrain_blocks: ResourceCache::new(budgets.terrain_block_bytes),
            loaded_models: ResourceCache::new(budgets.loaded_model_bytes),
            skinned_model_geometries: ResourceCache::new(Self::SKINNED_MODEL_GEOMETRY_BYTES),
            animation_clips: ResourceCache::new(Self::ANIMATION_CLIP_BYTES),
            loaded_trees: ResourceCache::new(Self::LOADED_TREE_BYTES),
            loaded_effects: ResourceCache::new(Self::LOADED_EFFECT_BYTES),
            interface_sheets: ResourceCache::new(Self::INTERFACE_SHEET_BYTES),
            interface_pictures: ResourceCache::new(Self::INTERFACE_PICTURE_BYTES),
            attribute_data: ResourceCache::new(Self::ATTRIBUTE_DATA_BYTES),
            property_catalog: OnceLock::new(),
        }
    }

    pub fn packs(&self) -> &PackCollection {
        &self.packs
    }

    /// Uploads the image file `bytes` as a world texture. A block compressed DDS file stays compressed on the
    /// graphics card (a quarter to an eighth of the memory of plain pixels) when the card can take it and the file
    /// carries its smaller copies; every other file is decoded and gets its smaller copies made here.
    fn upload_world_texture(gpu: &GpuHandle, pack_path: &str, bytes: &[u8]) -> Result<GpuTexture> {
        let stored_blocks = BlockCompressedImage::read(bytes).filter(|image| image.has_full_chain() && GpuTexture::supports_block_compression(&gpu.device));
        if let Some(image) = stored_blocks {
            let compression = match image.compression {
                block_compressed_image::BlockCompression::Dxt1 => BlockCompression::Bc1,
                block_compressed_image::BlockCompression::Dxt3 => BlockCompression::Bc2,
                block_compressed_image::BlockCompression::Dxt5 => BlockCompression::Bc3,
            };
            let levels: Vec<&[u8]> = image.levels.iter().map(|level| level.blocks.as_slice()).collect();
            return Ok(GpuTexture::from_block_compressed(&gpu.device, &gpu.queue, pack_path, image.width, image.height, compression, &levels)?);
        }
        let image = DecodedImage::decode(bytes, pack_path)?;
        Ok(GpuTexture::from_rgba8(&gpu.device, &gpu.queue, pack_path, image.width, image.height, &image.rgba, MipMapping::Generated)?)
    }

    /// The texture at `pack_path` (TGA, DDS, ...), with mip levels, as world surfaces use it.
    pub fn texture(&self, gpu: &GpuHandle, pack_path: &str) -> Result<Arc<GpuTexture>> {
        let pack_path = normalized_pack_path(pack_path);
        self.textures.get_or_load(&pack_path, || {
            let bytes = self.packs.read(&pack_path).with_context(|| format!("doku bulunamadı: {pack_path}"))?;
            let texture = Self::upload_world_texture(gpu, &pack_path, &bytes)?;
            let size_bytes = texture.memory_bytes;
            Ok((texture, size_bytes))
        })
    }

    /// A 1x1 texture of one color (stand-in for missing textures, untextured surfaces).
    pub fn solid_color_texture(&self, gpu: &GpuHandle, rgba: [u8; 4]) -> Result<Arc<GpuTexture>> {
        // A name no pack path can collide with.
        let name = format!("<solid color {:02x}{:02x}{:02x}{:02x}>", rgba[0], rgba[1], rgba[2], rgba[3]);
        self.textures.get_or_load(&name, || Ok((GpuTexture::solid_color(&gpu.device, &gpu.queue, &name, rgba), 4)))
    }

    /// The interface picture at `pack_path`: an image file, or a `.sub` file naming a part of one (item icons,
    /// window parts). Pictures cut from the same sheet share its upload.
    pub fn interface_picture(&self, context: &GpuContext, renderer: &Renderer, pack_path: &str) -> Result<Arc<LoadedInterfacePicture>> {
        let pack_path = normalized_pack_path(pack_path);
        self.interface_pictures.get_or_load(&pack_path, || {
            // Theme-local pictures keep custom artwork with its theme instead of requiring a client pack edit.
            // `theme:<theme-name>/<relative-path>` is deliberately separate from pack paths.
            if let Some(relative_path) = pack_path.strip_prefix("theme:") {
                let relative_path = std::path::Path::new(relative_path);
                anyhow::ensure!(relative_path.components().all(|component| matches!(component, std::path::Component::Normal(_))), "geçersiz tema resmi yolu: {pack_path}");
                let file_path = crate::interface_theme::themes_directory()?.join(relative_path);
                let bytes = std::fs::read(&file_path).with_context(|| format!("tema resmi bulunamadı: {}", file_path.display()))?;
                let sheet = self.interface_sheets.get_or_load(&pack_path, || InterfaceSheet::upload(context, renderer, &pack_path, &bytes))?;
                return Ok((LoadedInterfacePicture::new(sheet.image.clone(), None), Self::INTERFACE_PICTURE_COST_BYTES));
            }
            let location = PictureLocation::resolve(&self.packs, &pack_path)?;
            let sheet = self.interface_sheets.get_or_load(&location.sheet_path, || {
                let bytes = self.packs.read(&location.sheet_path).with_context(|| format!("arayüz resmi bulunamadı: {}", location.sheet_path))?;
                InterfaceSheet::upload(context, renderer, &location.sheet_path, &bytes)
            })?;
            Ok((LoadedInterfacePicture::new(sheet.image.clone(), location.source), Self::INTERFACE_PICTURE_COST_BYTES))
        })
    }

    /// The meshes of the Granny model at `pack_path`, uploaded once.
    pub fn model_geometry(&self, gpu: &GpuHandle, pack_path: &str) -> Result<Arc<ModelGeometry>> {
        let pack_path = normalized_pack_path(pack_path);
        self.model_geometries.get_or_load(&pack_path, || {
            let bytes = self.packs.read(&pack_path).with_context(|| format!("'{pack_path}' paketlerden okunamadı"))?;
            let model = StaticModel::parse(&bytes).with_context(|| format!("'{pack_path}' Granny modeli olarak çözülemedi"))?;
            let geometry = ModelGeometry::upload(&gpu.device, &pack_path, &model)?;
            let size_bytes = geometry.memory_bytes();
            Ok((geometry, size_bytes))
        })
    }

    /// The model at `pack_path` ready to draw, shared by every place it stands (a building placed a hundred times
    /// on a map has one set of materials).
    pub fn loaded_model(&self, gpu: &GpuHandle, factory: &WorldResourceFactory, pack_path: &str) -> Result<Arc<LoadedModel>> {
        let pack_path = normalized_pack_path(pack_path);
        self.loaded_models.get_or_load(&pack_path, || Ok((LoadedModel::load(self, &pack_path, gpu, factory)?, LoadedModel::CACHE_COST_BYTES)))
    }

    /// The effect of the script at `pack_path` ready to play; every place it stands on a map shares it.
    pub fn loaded_effect(&self, gpu: &GpuHandle, factory: &WorldResourceFactory, pack_path: &str) -> Result<Arc<LoadedEffect>> {
        let pack_path = normalized_pack_path(pack_path);
        self.loaded_effects.get_or_load(&pack_path, || {
            let effect = LoadedEffect::load(self, gpu, factory, &pack_path)?;
            let size_bytes = Self::LOADED_EFFECT_COST_BYTES + effect.mesh_memory_bytes();
            Ok((effect, size_bytes))
        })
    }

    /// The tree of the SpeedTree file at `pack_path` ready to draw, grown and uploaded once; every place it stands
    /// on a map shares it.
    pub fn loaded_tree(&self, gpu: &GpuHandle, factory: &WorldResourceFactory, pack_path: &str) -> Result<Arc<LoadedTree>> {
        let pack_path = normalized_pack_path(pack_path);
        self.loaded_trees.get_or_load(&pack_path, || {
            let tree = LoadedTree::load(self, &pack_path, gpu, factory)?;
            let size_bytes = tree.memory_bytes();
            Ok((tree, size_bytes))
        })
    }

    /// The meshes and skeletons of the Granny model at `pack_path`, uploaded once for skeletal animation; every
    /// [`AnimatedModel`](crate::animated_model::AnimatedModel) that shows the model shares them.
    pub fn skinned_model_geometry(&self, context: &GpuContext, pack_path: &str) -> Result<Arc<SkinnedModelGeometry>> {
        let pack_path = normalized_pack_path(pack_path);
        self.skinned_model_geometries.get_or_load(&pack_path, || {
            let bytes = self.packs.read(&pack_path).with_context(|| format!("'{pack_path}' paketlerden okunamadı"))?;
            let model = StaticModel::parse(&bytes).with_context(|| format!("'{pack_path}' Granny modeli olarak çözülemedi"))?;
            let geometry = SkinnedModelGeometry::upload(&context.device, &pack_path, &model)?;
            let size_bytes = geometry.memory_bytes();
            Ok((geometry, size_bytes))
        })
    }

    /// The animation of the Granny file at `pack_path` (a motion's `.gr2`; the first one, files carry one), read
    /// once.
    pub fn animation_clip(&self, pack_path: &str) -> Result<Arc<AnimationClip>> {
        let pack_path = normalized_pack_path(pack_path);
        self.animation_clips.get_or_load(&pack_path, || {
            let bytes = self.packs.read(&pack_path).with_context(|| format!("'{pack_path}' paketlerden okunamadı"))?;
            let animation = Animation::all_from_bytes(&bytes).with_context(|| format!("'{pack_path}' Granny dosyası olarak çözülemedi"))?.into_iter().next().with_context(|| format!("'{pack_path}' içinde animasyon yok"))?;
            let clip = AnimationClip { pack_path: pack_path.clone(), animation };
            let size_bytes = clip.memory_bytes();
            Ok((clip, size_bytes))
        })
    }

    /// The collision shapes and walkable surfaces of a building model: the `.mdatr` file at `pack_path`, read
    /// once. Most models have no such file; they get empty data (nothing to bump into, nothing to walk on). A file
    /// that is there and cannot be read is an error.
    pub fn attribute_data(&self, pack_path: &str) -> Result<Arc<AttributeData>> {
        let pack_path = normalized_pack_path(pack_path);
        self.attribute_data.get_or_load(&pack_path, || {
            let data = if self.packs.contains(&pack_path) {
                let bytes = self.packs.read(&pack_path).with_context(|| format!("'{pack_path}' paketlerden okunamadı"))?;
                AttributeData::parse(&bytes).with_context(|| format!("'{pack_path}' nesne öznitelik dosyası olarak çözülemedi"))?
            } else {
                AttributeData::default()
            };
            let size_bytes = (std::mem::size_of::<AttributeData>() + data.collision_volumes.len() * 128 + data.height_meshes.iter().map(|mesh| mesh.vertices.len() * 12 + 64).sum::<usize>()) as u64;
            Ok((data, size_bytes))
        })
    }

    /// Every property file of the packs by CRC.
    pub fn property_catalog(&self) -> &PropertyCatalog {
        self.property_catalog.get_or_init(|| PropertyCatalog::load(&self.packs))
    }

    /// One block of a map, uploaded once; blocks the camera left stay cached until the budget needs their room.
    /// A block the map does not have fails, and the failure is remembered like any other.
    pub fn terrain_block(&self, block_context: &TerrainBlockContext<'_>, coordinates: BlockCoordinates) -> Result<Arc<LoadedTerrainBlock>> {
        self.terrain_blocks.get_or_load(&block_context.map.block_resource_name(coordinates), || {
            let block = LoadedTerrainBlock::load(self, block_context, coordinates)?;
            let size_bytes = block.memory_bytes();
            Ok((block, size_bytes))
        })
    }

    pub fn terrain_block_statistics(&self) -> CacheStatistics {
        self.terrain_blocks.statistics()
    }

    pub fn texture_statistics(&self) -> CacheStatistics {
        self.textures.statistics()
    }

    pub fn model_geometry_statistics(&self) -> CacheStatistics {
        self.model_geometries.statistics()
    }

    pub fn skinned_model_geometry_statistics(&self) -> CacheStatistics {
        self.skinned_model_geometries.statistics()
    }

    pub fn loaded_tree_statistics(&self) -> CacheStatistics {
        self.loaded_trees.statistics()
    }

    pub fn interface_sheet_statistics(&self) -> CacheStatistics {
        self.interface_sheets.statistics()
    }

    pub fn animation_clip_statistics(&self) -> CacheStatistics {
        self.animation_clips.statistics()
    }
}
