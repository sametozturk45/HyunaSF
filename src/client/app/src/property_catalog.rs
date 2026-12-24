//! Every property file of the packs by its CRC. Maps name the things placed on them (buildings, trees, effects,
//! sounds) only by that number, so the client reads the whole `property/` folder once at start
//! (`CPropertyManager::Initialize`) and looks placed objects up in memory afterwards.

use std::collections::HashMap;

use hyunasf_assets::client_pack::PackCollection;
use hyunasf_assets::client_pack::hash_table_order::unordered_map_walk;
use hyunasf_assets::formats::terrain::property::ObjectProperty;

/// The one pack whose property files the client registers (`CPropertyManager::Initialize("pack/property")`).
const PROPERTY_PACK_NAME: &str = "property";
/// Folder of the property files inside the packs.
const PROPERTY_DIRECTORY: &str = "property/";
/// Property files end in `.pr` plus one letter for their kind (`.prb` building, `.prt` tree, ...).
const PROPERTY_EXTENSION_PREFIX: &str = ".pr";
/// The editor's list of reserved CRCs lives in the same folder and is not a property (`CPropertyManager` skips it).
const RESERVED_CRC_FILE: &str = "property/reserve";

/// True for pack paths that are property files.
pub fn is_property_path(pack_path: &str) -> bool {
    let has_property_extension = pack_path.len() > PROPERTY_EXTENSION_PREFIX.len() + 1 && pack_path.is_char_boundary(pack_path.len() - 4) && pack_path[pack_path.len() - 4..].starts_with(PROPERTY_EXTENSION_PREFIX);
    pack_path.starts_with(PROPERTY_DIRECTORY) && pack_path != RESERVED_CRC_FILE && has_property_extension
}

#[derive(Debug, Default)]
pub struct PropertyCatalog {
    properties_by_crc: HashMap<u32, ObjectProperty>,
    /// Property files that could not be read or parsed.
    pub unreadable_file_count: usize,
}

impl PropertyCatalog {
    /// Reads every property file of the property pack. When several files carry the same CRC the one registered last
    /// wins, and the client registers them in the order its table of the pack's files is walked
    /// ([`unordered_map_walk`]). About 1500 of the shipped files share a CRC with another one, so this order decides
    /// what stands on the maps. A winner whose model or tree is in no pack stays: the original client draws nothing
    /// there either.
    pub fn load(packs: &PackCollection) -> Self {
        let mut catalog = Self::default();
        let Ok(archive) = packs.archive(PROPERTY_PACK_NAME) else { return catalog };
        let entries = archive.entries();
        let filename_crcs: Vec<u32> = entries.iter().map(|entry| entry.filename_crc).collect();
        for position in unordered_map_walk(&filename_crcs) {
            let pack_path = &entries[position].filename;
            if !is_property_path(pack_path) {
                continue;
            }
            // By path, not from this pack: another pack may hold the copy that wins (`CEterPackManager::Get`).
            match packs.read(pack_path).ok().and_then(|data| ObjectProperty::parse(&data).ok()) {
                Some(property) => catalog.insert(property),
                None => catalog.unreadable_file_count += 1,
            }
        }
        catalog
    }

    pub fn insert(&mut self, property: ObjectProperty) {
        self.properties_by_crc.insert(property.crc, property);
    }

    /// The property a placed object's CRC names.
    pub fn get(&self, crc: u32) -> Option<&ObjectProperty> {
        self.properties_by_crc.get(&crc)
    }

    pub fn len(&self) -> usize {
        self.properties_by_crc.len()
    }

    pub fn is_empty(&self) -> bool {
        self.properties_by_crc.is_empty()
    }
}

#[cfg(test)]
#[path = "../../../../tests/unit/client/app/property_catalog.rs"]
mod tests;
