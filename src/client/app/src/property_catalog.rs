//! Every property file of the packs by its CRC. Maps name the things placed on them (buildings, trees, effects,
//! sounds) only by that number, so the client reads the whole `property/` folder once at start
//! (`CPropertyManager::Initialize`) and looks placed objects up in memory afterwards.

use std::collections::{HashMap, HashSet};

use hyunasf_assets::client_pack::PackCollection;
use hyunasf_assets::formats::terrain::property::ObjectProperty;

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
    /// The CRCs whose property names a file that exists, or needs none ([`Self::insert_checked`]).
    drawable_crcs: HashSet<u32>,
    /// Property files that could not be read or parsed.
    pub unreadable_file_count: usize,
}

impl PropertyCatalog {
    /// Reads every property file of `packs`. When two files carry the same CRC the one read later wins, as in the
    /// client; packs are visited in their priority order. One exception: a property whose model, tree or effect
    /// file is in no pack never takes the place of one whose file is there. The shipped data has copies of whole
    /// property folders that name files which were never packed (`tree/shye/grass/plant_bush.spt` beside
    /// `tree/plants/plant_bush.spt`); which copy the old client ends up with depends on the order of its hash
    /// table, and the copy that can be drawn is the only useful answer.
    pub fn load(packs: &PackCollection) -> Self {
        let mut catalog = Self::default();
        for (_, archive) in packs.archives() {
            let Ok(archive) = archive else { continue };
            for entry in archive.entries() {
                let pack_path = entry.filename.replace('\\', "/").to_lowercase();
                if !is_property_path(&pack_path) {
                    continue;
                }
                match archive.read(entry).ok().and_then(|data| ObjectProperty::parse(&data).ok()) {
                    Some(property) => {
                        let is_drawable = property.main_file().is_none_or(|file| packs.contains(file));
                        catalog.insert_checked(property, is_drawable);
                    }
                    None => catalog.unreadable_file_count += 1,
                }
            }
        }
        catalog
    }

    pub fn insert(&mut self, property: ObjectProperty) {
        self.properties_by_crc.insert(property.crc, property);
    }

    /// Adds a property that is known to be drawable (its file exists) or not: it takes the place of an earlier
    /// one with the same CRC, unless that one can be drawn and this one cannot.
    pub fn insert_checked(&mut self, property: ObjectProperty, is_drawable: bool) {
        if is_drawable {
            self.drawable_crcs.insert(property.crc);
        }
        if is_drawable || !self.drawable_crcs.contains(&property.crc) {
            self.insert(property);
        }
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
