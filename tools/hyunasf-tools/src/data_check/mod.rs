//! Validators of the server's locale data files (`data-check`): every finding names `file:line` and says what the
//! server does with the line (refuses to boot, skips it, or reads something the author probably did not mean).
//!
//! The rules come from the loader that reads the file:
//! * the Rust server's loader where it exists (`hyunasf_game_service::drop_tables`, `spawn_rules`, `map_regions`), so
//!   "the server skips this line" means *our* server;
//! * otherwise the original C++ loader (`extern/legacy/server/src/Server/game/src`, named in each module), which is
//!   the authority for files the Rust server does not read yet.
//!
//! Layout (Strategy + registry, like the commands): every file family is a [`DataCheck`]; [`registry`] lists them;
//! [`run_checks`] runs a selection. A check is pure: it reads a [`DataSet`] already in memory ([`loader`] does the
//! I/O), so it is unit tested with small texts.

pub mod drops;
pub mod groups;
pub mod loader;
pub mod maps;
pub mod references;
pub mod shops;
pub mod special_items;
pub mod tables;

use std::collections::BTreeMap;

use crate::issues::{Issue, Severity};
use crate::quest::object_tree::SourceFile;

pub use references::DataReferences;

/// One map folder below `locale/map/` with the text files a check reads (binary files only by size).
#[derive(Debug, Clone, Default)]
pub struct MapFolder {
    pub name: String,
    /// File name (exact case) -> content.
    pub files: BTreeMap<String, Vec<u8>>,
    /// Files that are not read as text (`server_attr`), name -> size in bytes.
    pub binary_sizes: BTreeMap<String, u64>,
}

/// Everything the checks read, already in memory.
#[derive(Debug, Default)]
pub struct DataSet {
    /// Locale file name (`mob_drop_item.txt`) -> content decoded one byte per character; `None` when missing.
    pub locale_files: BTreeMap<String, Option<String>>,
    /// `locale/map/index`, `None` when missing.
    pub map_index: Option<String>,
    pub maps: Vec<MapFolder>,
    /// The compiled quest tree (`quest/object/**`), plus `questlib.lua` and `libraries/`, for checks that look at
    /// what the scripts use.
    pub quest_files: Vec<SourceFile>,
    pub references: DataReferences,
}

impl DataSet {
    /// The text of a locale file (`None` when it is missing or was not loaded).
    pub fn locale_text(&self, file_name: &str) -> Option<&str> {
        self.locale_files.get(file_name).and_then(Option::as_deref)
    }
}

/// One family of data files with its rules.
pub trait DataCheck {
    /// Short name used on the command line (`drops`).
    fn name(&self) -> &'static str;
    /// One line for `--help` / the list (Turkish).
    fn description(&self) -> &'static str;
    /// The locale files this check reads (the loader reads only what the selected checks need).
    fn locale_files(&self) -> &'static [&'static str];
    /// Whether the check reads the map folders.
    fn reads_maps(&self) -> bool {
        false
    }
    /// Whether the check reads the quest scripts.
    fn reads_quests(&self) -> bool {
        false
    }
    fn check(&self, data: &DataSet) -> Vec<Issue>;
}

/// Every check, in report order.
pub fn registry() -> Vec<Box<dyn DataCheck>> {
    vec![
        Box::new(drops::DropCheck),
        Box::new(groups::GroupCheck),
        Box::new(special_items::SpecialItemGroupCheck),
        Box::new(shops::ShopCheck),
        Box::new(tables::CraftingCheck),
        Box::new(tables::FishingCheck),
        Box::new(tables::SkillPowerCheck),
        Box::new(tables::LocaleStringCheck),
        Box::new(tables::TranslateCheck),
        Box::new(maps::MapCheck),
    ]
}

/// Runs `checks` on `data`.
pub fn run_checks(checks: &[Box<dyn DataCheck>], data: &DataSet) -> Vec<Issue> {
    checks.iter().flat_map(|check| check.check(data)).collect()
}

/// `file:line` (or just the file for line 0).
pub fn location(file_name: &str, line: usize) -> String {
    if line == 0 { file_name.to_string() } else { format!("{file_name}:{line}") }
}

/// A finding at `file:line`.
pub fn issue(severity: Severity, file_name: &str, line: usize, message: impl Into<String>) -> Issue {
    Issue::new(severity, location(file_name, line), message)
}

/// The text of a locale file, or a finding saying it is missing.
pub fn required_text<'data>(data: &'data DataSet, file_name: &str, missing_severity: Severity, issues: &mut Vec<Issue>) -> Option<&'data str> {
    let text = data.locale_text(file_name);
    if text.is_none() {
        issues.push(issue(missing_severity, file_name, 0, "dosya yok ya da okunamadı"));
    }
    text
}

#[cfg(test)]
pub(crate) mod test_support {
    use super::*;
    use crate::game_data::catalog::test_support::{item, mob};
    use crate::game_data::catalog::{ItemCatalog, MobCatalog};

    /// A data set with items 19 (`sword`), 27001 (`potion`), 30001 and mobs 101, 102, 20001; groups from the texts.
    pub fn data_set(files: &[(&str, &str)]) -> DataSet {
        let items = ItemCatalog::from_tables(&[item(19, 0, "sword", 0, 0), item(27001, 0, "potion", 0, 0), item(30001, 0, "ore", 0, 0)]);
        let mobs = MobCatalog::from_tables(&[mob(101, 0), mob(102, 0), mob(20001, 0)]);
        let locale_files: BTreeMap<String, Option<String>> = files.iter().map(|(name, text)| (name.to_string(), Some(text.to_string()))).collect();
        let group_text = locale_files.get("group.txt").cloned().flatten().unwrap_or_default();
        let group_group_text = locale_files.get("group_group.txt").cloned().flatten().unwrap_or_default();
        DataSet { locale_files, references: DataReferences::new(items, mobs, &group_text, &group_group_text), ..DataSet::default() }
    }

    /// `(severity, location, message)` of every finding, for compact asserts.
    pub fn summarize(issues: &[Issue]) -> Vec<(Severity, String, String)> {
        issues.iter().map(|issue| (issue.severity, issue.location.clone(), issue.message.clone())).collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn check_names_are_unique() {
        let checks = registry();
        let mut names: Vec<&str> = checks.iter().map(|check| check.name()).collect();
        names.sort_unstable();
        names.dedup();
        assert_eq!(names.len(), checks.len());
    }

    #[test]
    fn locations_name_the_line() {
        assert_eq!(location("a.txt", 3), "a.txt:3");
        assert_eq!(location("a.txt", 0), "a.txt");
    }
}
