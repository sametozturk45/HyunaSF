//! All packs of a client installation, as the client sees them: the `Index` file lists the packs, a path is looked up
//! across them. Corresponds to `UserInterface/UserInterface.cpp` (`PackInitialize`, which reads `pack/Index`) and
//! `EterPack/EterPackManager.cpp` (`RegisterPack`, `GetFromPack`).
//!
//! Lookup order: packs earlier in `Index` win (the client's file dictionary returns the first registered entry of a
//! name, which is how the patch packs at the top of the list override the base packs).
//!
//! Nothing is read when the collection is created except the small `Index` file. A single pack's index is read when
//! that pack is asked for; the combined lookup table reads every index once (in parallel) on the first path lookup.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::OnceLock;

use anyhow::{Context, Result, anyhow, bail};

use super::archive::{INDEX_FILE_EXTENSION, PackArchive};
use crate::formats::eter_pack_index::{PackEntry, normalize_pack_path};

/// Name of the pack list file inside the pack directory.
pub const PACK_LIST_FILE_NAME: &str = "Index";

/// Parses `Index`: a first line `PACK` or `FILE`, then pairs of lines (directory prefix, pack name).
pub fn parse_pack_list(text: &str) -> Result<Vec<String>> {
    let mut lines = text.lines().map(str::trim);
    match lines.next() {
        Some("PACK" | "FILE") => {}
        _ => bail!("paket listesinin ilk satırı 'PACK' ya da 'FILE' olmalı"),
    }
    let lines: Vec<&str> = lines.collect();
    let mut names: Vec<String> = Vec::new();
    for pair in lines.chunks(2) {
        if let [_directory_prefix, name] = pair
            && !name.is_empty()
            && !names.iter().any(|known| known == name)
        {
            names.push((*name).to_string());
        }
    }
    Ok(names)
}

/// Where a path was found.
#[derive(Debug, Clone, Copy)]
struct EntryLocation {
    pack: usize,
    entry: usize,
}

pub struct PackCollection {
    directory: PathBuf,
    pack_names: Vec<String>,
    archives: Vec<OnceLock<std::result::Result<PackArchive, String>>>,
    locations: OnceLock<HashMap<String, EntryLocation>>,
}

/// A file found in the collection.
pub struct LocatedEntry<'collection> {
    pub archive: &'collection PackArchive,
    pub entry: &'collection PackEntry,
}

impl LocatedEntry<'_> {
    pub fn read(&self) -> Result<Vec<u8>> {
        self.archive.read(self.entry)
    }
}

impl PackCollection {
    /// Reads `<directory>/Index`. Packs listed there but missing on disk are skipped; packs on disk that are not
    /// listed are not part of the collection (the client would not load them either).
    pub fn open(directory: &Path) -> Result<Self> {
        let list_path = directory.join(PACK_LIST_FILE_NAME);
        let text = std::fs::read_to_string(&list_path).with_context(|| format!("{} okunamadı", list_path.display()))?;
        let pack_names: Vec<String> = parse_pack_list(&text).with_context(|| list_path.display().to_string())?.into_iter().filter(|name| directory.join(format!("{name}.{INDEX_FILE_EXTENSION}")).is_file()).collect();
        Ok(Self::with_pack_names(directory, pack_names))
    }

    /// A collection of the given packs, in priority order.
    pub fn with_pack_names(directory: &Path, pack_names: Vec<String>) -> Self {
        let archives = pack_names.iter().map(|_| OnceLock::new()).collect();
        Self { directory: directory.to_path_buf(), pack_names, archives, locations: OnceLock::new() }
    }

    pub fn directory(&self) -> &Path {
        &self.directory
    }

    /// Pack names in priority order.
    pub fn pack_names(&self) -> &[String] {
        &self.pack_names
    }

    fn archive_at(&self, position: usize) -> Result<&PackArchive> {
        self.archives[position].get_or_init(|| PackArchive::open(&self.directory, &self.pack_names[position]).map_err(|error| format!("{error:#}"))).as_ref().map_err(|error| anyhow!("{error}"))
    }

    /// One pack by name (reads its index on first use).
    pub fn archive(&self, name: &str) -> Result<&PackArchive> {
        let position = self.pack_names.iter().position(|known| known.eq_ignore_ascii_case(name)).ok_or_else(|| anyhow!("'{name}' adında bir paket yok"))?;
        self.archive_at(position)
    }

    /// Every pack that can be opened, in priority order, with the error text of those that cannot.
    pub fn archives(&self) -> Vec<(&str, Result<&PackArchive>)> {
        self.load_all_indexes();
        self.pack_names.iter().enumerate().map(|(position, name)| (name.as_str(), self.archive_at(position))).collect()
    }

    /// Reads every pack index that is not loaded yet, one thread per pack.
    fn load_all_indexes(&self) {
        std::thread::scope(|scope| {
            for position in 0..self.pack_names.len() {
                if self.archives[position].get().is_none() {
                    scope.spawn(move || {
                        let _ = self.archive_at(position);
                    });
                }
            }
        });
    }

    fn locations(&self) -> &HashMap<String, EntryLocation> {
        self.locations.get_or_init(|| {
            self.load_all_indexes();
            let mut locations = HashMap::new();
            for pack in 0..self.pack_names.len() {
                if let Ok(archive) = self.archive_at(pack) {
                    for (entry, pack_entry) in archive.entries().iter().enumerate() {
                        // The first pack holding a name wins; inside one pack the last record of a name wins.
                        match locations.get(&pack_entry.filename) {
                            Some(EntryLocation { pack: known_pack, .. }) if *known_pack != pack => {}
                            _ => {
                                locations.insert(pack_entry.filename.clone(), EntryLocation { pack, entry });
                            }
                        }
                    }
                }
            }
            locations
        })
    }

    /// Looks `path` up across the packs (case insensitive, `\` or `/`).
    pub fn find(&self, path: &str) -> Option<LocatedEntry<'_>> {
        let location = *self.locations().get(&normalize_pack_path(path))?;
        let archive = self.archive_at(location.pack).ok()?;
        Some(LocatedEntry { archive, entry: &archive.entries()[location.entry] })
    }

    /// True when some pack holds `path`.
    pub fn contains(&self, path: &str) -> bool {
        self.locations().contains_key(&normalize_pack_path(path))
    }

    /// The decoded content of `path`.
    pub fn read(&self, path: &str) -> Result<Vec<u8>> {
        self.find(path).ok_or_else(|| anyhow!("'{path}' hiçbir pakette yok"))?.read()
    }

    /// Number of distinct paths across all packs.
    pub fn distinct_path_count(&self) -> usize {
        self.locations().len()
    }
}

#[cfg(test)]
#[path = "../../../../../tests/unit/shared/assets/client_pack/collection.rs"]
mod tests;
