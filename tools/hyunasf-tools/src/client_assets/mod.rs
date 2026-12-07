//! Client assets for items and mobs: which icon / 3D model a vnum uses, and the decoded images.
//!
//! * [`ClientAssets`]: the pack collection plus the client's asset tables, all loaded on first use.
//!   - items: `item_list.txt` in the root pack (`ENABLE_LOAD_ITEM_LIST_FROM_ROOT` in
//!     `UserInterface/PythonApplication.cpp`), read by [`crate::formats::item_list`];
//!   - mobs / NPCs: `npclist.txt` in the root pack (`UserInterface/PythonLoading.cpp`), read by
//!     [`crate::formats::npc_list`], then the race description `<race>.msm` whose `BaseModelFileName` is the model.
//! * [`decoded_image`]: TGA / DDS / PNG / JPEG decoding.
//! * [`image_cache`]: disk cache of decoded images.
//! * [`missing_objects`]: placed map objects whose model exists in no pack, and area files without them.

pub mod decoded_image;
pub mod image_cache;
pub mod missing_objects;

use std::collections::HashMap;
use std::path::Path;
use std::sync::{Mutex, OnceLock, PoisonError};

use anyhow::{Result, anyhow};

pub use self::decoded_image::DecodedImage;
pub use self::image_cache::ImageCache;
use self::image_cache::cache_file_name;
use crate::client_pack::PackCollection;
use crate::formats::eter_pack_index::normalize_pack_path;
use crate::formats::item_list::{ItemAssetTable, ItemAssets};
use crate::formats::npc_list::RaceTable;
use crate::formats::race_description::base_model_file_name;
use crate::formats::sub_image::SubImage;

/// Path of the item asset table inside the packs.
pub use crate::formats::item_list::ITEM_LIST_PATH;
/// Path of the race table inside the packs.
pub const NPC_LIST_PATH: &str = "npclist.txt";

pub struct ClientAssets {
    packs: PackCollection,
    item_table: OnceLock<ItemAssetTable>,
    race_table: OnceLock<RaceTable>,
    /// Resolved mob models (`None` = looked up, has none).
    mob_model_paths: Mutex<HashMap<u32, Option<String>>>,
    image_cache: Option<ImageCache>,
}

impl ClientAssets {
    /// Opens the packs in `pack_directory` (only the pack list is read). Decoded images are cached in
    /// `cache_directory` when one is given.
    pub fn open(pack_directory: &Path, cache_directory: Option<&Path>) -> Result<Self> {
        Ok(Self {
            packs: PackCollection::open(pack_directory)?,
            item_table: OnceLock::new(),
            race_table: OnceLock::new(),
            mob_model_paths: Mutex::default(),
            image_cache: cache_directory.map(|directory| ImageCache::new(directory.join("images"))),
        })
    }

    pub fn packs(&self) -> &PackCollection {
        &self.packs
    }

    /// The item asset table (empty when the packs do not hold one).
    pub fn item_table(&self) -> &ItemAssetTable {
        self.item_table.get_or_init(|| self.packs.read(ITEM_LIST_PATH).map(|bytes| ItemAssetTable::parse(&bytes)).unwrap_or_default())
    }

    /// The race table (empty when the packs do not hold one).
    pub fn race_table(&self) -> &RaceTable {
        self.race_table.get_or_init(|| self.packs.read(NPC_LIST_PATH).map(|bytes| RaceTable::parse(&bytes)).unwrap_or_default())
    }

    pub fn item_assets(&self, vnum: u32) -> Option<&ItemAssets> {
        self.item_table().get(vnum)
    }

    /// The item's icon path, when the table names one.
    pub fn item_icon_path(&self, vnum: u32) -> Option<&str> {
        self.item_assets(vnum).map(|assets| assets.icon_path.as_str())
    }

    /// The item's model path, when the table names one and the packs hold it.
    pub fn item_model_path(&self, vnum: u32) -> Option<String> {
        let path = self.item_assets(vnum)?.model_path.as_deref()?;
        self.packs.contains(path).then(|| normalize_pack_path(path))
    }

    /// The mob's base model path: race name from the race table, then the first race description found in the packs.
    pub fn mob_model_path(&self, vnum: u32) -> Option<String> {
        if let Some(known) = self.mob_model_paths.lock().unwrap_or_else(PoisonError::into_inner).get(&vnum) {
            return known.clone();
        }
        let resolved = self.race_table().race_description_candidates(vnum).into_iter().find_map(|candidate| {
            let model = base_model_file_name(&self.packs.read(&candidate).ok()?)?;
            self.packs.contains(&model).then(|| normalize_pack_path(&model))
        });
        self.mob_model_paths.lock().unwrap_or_else(PoisonError::into_inner).insert(vnum, resolved.clone());
        resolved
    }

    /// Decodes the image at `path`; a `.sub` description is followed to the rectangle it describes.
    pub fn load_image(&self, path: &str) -> Result<DecodedImage> {
        let located = self.packs.find(path).ok_or_else(|| anyhow!("'{path}' hiçbir pakette yok"))?;
        let cache_name = cache_file_name(located.archive.name(), &located.entry.filename, located.entry.data_crc, "");
        if let Some(cached) = self.image_cache.as_ref().and_then(|cache| cache.load(&cache_name)) {
            return Ok(cached);
        }
        let bytes = located.read()?;
        let image = if located.entry.filename.ends_with(".sub") {
            let description = SubImage::parse(&bytes, &located.entry.filename).ok_or_else(|| anyhow!("'{path}' geçerli bir alt görsel tanımı değil"))?;
            let sheet = self.packs.read(&description.image_path)?;
            DecodedImage::decode(&sheet, &description.image_path)?.cropped(description.left, description.top, description.right, description.bottom)
        } else {
            DecodedImage::decode(&bytes, &located.entry.filename)?
        };
        if let Some(cache) = &self.image_cache {
            cache.store(&cache_name, &image);
        }
        Ok(image)
    }

    /// The decoded icon of an item.
    pub fn load_item_icon(&self, vnum: u32) -> Result<DecodedImage> {
        let path = self.item_icon_path(vnum).ok_or_else(|| anyhow!("{vnum} için simge tanımlı değil"))?;
        self.load_image(path)
    }
}
