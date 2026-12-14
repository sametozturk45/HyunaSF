//! Reads what the selected checks need into a [`DataSet`]: the only file I/O of `data_check`.
//!
//! Locale files are decoded one byte per character (they are CP949 / latin1 text; names are compared as bytes, like
//! the servers do). Map folders: text files are read whole, `server_attr` only by size. The proto tables are read with
//! the server's own loader; when they cannot be read the cross checks are skipped and a finding says so.

use std::collections::BTreeSet;
use std::path::Path;

use anyhow::{Context, Result};

use super::{DataCheck, DataReferences, DataSet, MapFolder};
use crate::context::DataPaths;
use crate::formats::latin1::decode_latin1;
use crate::game_data::{load_item_catalog, load_mob_catalog};
use crate::issues::{Issue, Severity};
use crate::quest::loader::{read_library_scripts, read_object_tree};

/// Map folder files that are binary (read by size only).
const BINARY_MAP_FILES: [&str; 1] = ["server_attr"];
/// Group files every reference set needs.
const GROUP_FILES: [&str; 2] = ["group.txt", "group_group.txt"];

/// Loads the data the `checks` read. Problems reading the proto tables or the quest tree come back as findings.
pub fn load_data_set(paths: &DataPaths, checks: &[Box<dyn DataCheck>]) -> Result<(DataSet, Vec<Issue>)> {
    let locale = paths.locale_directory();
    let mut load_issues = Vec::new();
    let mut data = DataSet::default();
    let wanted: BTreeSet<&str> = checks.iter().flat_map(|check| check.locale_files().iter().copied()).chain(GROUP_FILES).collect();
    for file in wanted {
        let content = std::fs::read(locale.join(file)).ok().map(|bytes| decode_latin1(&bytes));
        data.locale_files.insert(file.to_string(), content);
    }
    if checks.iter().any(|check| check.reads_maps()) {
        let map_directory = locale.join("map");
        data.map_index = std::fs::read(map_directory.join("index")).ok().map(|bytes| decode_latin1(&bytes));
        data.maps = read_map_folders(&map_directory)?;
    }
    if checks.iter().any(|check| check.reads_quests()) {
        let quest_directory = paths.quest_directory();
        match read_object_tree(&quest_directory) {
            Ok(files) => data.quest_files.extend(files.into_iter().map(|mut file| {
                file.relative_path = format!("object/{}", file.relative_path);
                file
            })),
            Err(error) => load_issues.push(Issue::new(Severity::Warning, "quest/object", format!("okunamadı, quest metinleri denetlenmedi: {error:#}"))),
        }
        data.quest_files.extend(read_library_scripts(&quest_directory).unwrap_or_default());
    }
    let conf = paths.conf_directory();
    let items = load_item_catalog(&conf).unwrap_or_else(|error| {
        load_issues.push(Issue::new(Severity::Warning, "item_proto.txt", format!("okunamadı, eşya çapraz denetimleri atlandı: {error:#}")));
        Default::default()
    });
    let mobs = load_mob_catalog(&conf).unwrap_or_else(|error| {
        load_issues.push(Issue::new(Severity::Warning, "mob_proto.txt", format!("okunamadı, canavar çapraz denetimleri atlandı: {error:#}")));
        Default::default()
    });
    let text_of = |file: &str| data.locale_text(file).unwrap_or_default().to_string();
    data.references = DataReferences::new(items, mobs, &text_of(GROUP_FILES[0]), &text_of(GROUP_FILES[1]));
    Ok((data, load_issues))
}

/// Every folder below `map/` with its files.
pub fn read_map_folders(map_directory: &Path) -> Result<Vec<MapFolder>> {
    let mut folders = Vec::new();
    let entries = std::fs::read_dir(map_directory).with_context(|| format!("{} okunamadı", map_directory.display()))?;
    for entry in entries.filter_map(Result::ok).filter(|entry| entry.path().is_dir()) {
        folders.push(read_map_folder(&entry.path())?);
    }
    folders.sort_by(|left, right| left.name.cmp(&right.name));
    Ok(folders)
}

/// One map folder.
pub fn read_map_folder(directory: &Path) -> Result<MapFolder> {
    let mut folder = MapFolder { name: directory.file_name().map(|name| name.to_string_lossy().into_owned()).unwrap_or_default(), ..MapFolder::default() };
    let entries = std::fs::read_dir(directory).with_context(|| format!("{} okunamadı", directory.display()))?;
    for entry in entries.filter_map(Result::ok).filter(|entry| entry.path().is_file()) {
        let name = entry.file_name().to_string_lossy().into_owned();
        if BINARY_MAP_FILES.contains(&name.as_str()) {
            folder.binary_sizes.insert(name, entry.metadata().map(|metadata| metadata.len()).unwrap_or(0));
        } else {
            let content = std::fs::read(entry.path()).with_context(|| format!("{} okunamadı", entry.path().display()))?;
            folder.files.insert(name, content);
        }
    }
    Ok(folder)
}
