//! What the application remembers between runs: the repository root, the theme, the last opened command and the last
//! arguments of every command. Stored as one JSON file, `settings.json`, in the user's configuration directory
//! (`$XDG_CONFIG_HOME/hyunasf-toolkit/`, or `~/.config/hyunasf-toolkit/`).
//!
//! Secret arguments never reach this file: the forms are stored through `FormValues::without_sensitive`.

use std::collections::BTreeMap;
use std::io;
use std::path::{Path, PathBuf};

use hyunasf_tools::localization::LanguageCode;
use serde::{Deserialize, Serialize};

use crate::catalog::filters::{ItemFilters, MobFilters};
use crate::invocation::FormValues;

/// Folder name inside the configuration directory.
const APPLICATION_DIRECTORY: &str = "hyunasf-toolkit";
const SETTINGS_FILE_NAME: &str = "settings.json";

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ThemeChoice {
    /// Follow the desktop.
    #[default]
    System,
    Dark,
    Light,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    /// Repository root typed by the user; empty means "find it like the command line program does".
    pub repository_root: String,
    pub theme: ThemeChoice,
    /// Code of the language item and mob names are shown in (`tr`); `None` = Turkish.
    pub language: Option<String>,
    /// Path of the command that was open last (`["proto", "list"]`).
    pub last_command: Vec<String>,
    /// Last used arguments by command path (`proto list`).
    pub remembered_arguments: BTreeMap<String, FormValues>,
    /// Key of the page that was open last (`items`).
    pub last_page: String,
    /// The filters of the item and mob galleries, and whether their panels are open (`None`: open).
    pub item_filters: ItemFilters,
    pub mob_filters: MobFilters,
    pub filter_panel_open: Option<bool>,
    /// Whether the menu on the left shows the page names (`None`: decided by the window's width).
    pub menu_expanded: Option<bool>,
    /// The items and mobs opened last, newest first.
    pub recent_entries: Vec<RecentEntry>,
}

/// An item or a mob the user opened.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RecentEntry {
    pub kind: RecentKind,
    pub vnum: u32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RecentKind {
    Item,
    Mob,
}

/// How many recent entries are kept.
pub const RECENT_ENTRY_LIMIT: usize = 12;

impl Settings {
    /// The repository root to hand to the commands (`None`: automatic discovery).
    pub fn repository_override(&self) -> Option<&str> {
        Some(self.repository_root.trim()).filter(|root| !root.is_empty())
    }

    /// The language names are shown in: the stored one, Turkish when nothing (or something unknown) is stored.
    pub fn preferred_language(&self) -> LanguageCode {
        self.language.as_deref().and_then(LanguageCode::from_code).unwrap_or(LanguageCode::Tr)
    }

    /// Puts `entry` at the front of the recent list (without duplicates, at most [`RECENT_ENTRY_LIMIT`]).
    pub fn remember_recent(&mut self, entry: RecentEntry) {
        self.recent_entries.retain(|known| *known != entry);
        self.recent_entries.insert(0, entry);
        self.recent_entries.truncate(RECENT_ENTRY_LIMIT);
    }

    /// Reads the settings; a missing or unreadable file gives the defaults (the application must always start).
    pub fn load(file: &Path) -> Self {
        std::fs::read_to_string(file).ok().and_then(|content| serde_json::from_str(&content).ok()).unwrap_or_default()
    }

    /// Writes the settings: first to a temporary file next to the target, then renamed over it, so a crash never leaves
    /// half a file.
    pub fn save(&self, file: &Path) -> io::Result<()> {
        if let Some(parent) = file.parent() {
            std::fs::create_dir_all(parent)?;
        }
        let temporary_file = file.with_extension("json.new");
        std::fs::write(&temporary_file, serde_json::to_string_pretty(self).map_err(io::Error::other)?)?;
        std::fs::rename(&temporary_file, file)
    }
}

/// Where the settings file lives, given a way to read environment variables (`None` when no home is known).
pub fn settings_file(environment: impl Fn(&str) -> Option<String>) -> Option<PathBuf> {
    let absolute = |name: &str| environment(name).map(PathBuf::from).filter(|path| path.is_absolute());
    let configuration_directory = absolute("XDG_CONFIG_HOME").or_else(|| absolute("HOME").map(|home| home.join(".config")))?;
    Some(configuration_directory.join(APPLICATION_DIRECTORY).join(SETTINGS_FILE_NAME))
}

/// [`settings_file`] for the real process environment.
pub fn default_settings_file() -> Option<PathBuf> {
    settings_file(|name| std::env::var(name).ok())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::catalog::filters::{CharacterClass, TriState};
    use crate::invocation::ArgumentValue;

    fn environment<'a>(variables: &'a [(&'a str, &'a str)]) -> impl Fn(&str) -> Option<String> + 'a {
        move |name| variables.iter().find(|(key, _)| *key == name).map(|(_, value)| value.to_string())
    }

    /// A fresh directory under the build output's temporary folder (never the user's home).
    fn scratch_directory(name: &str) -> PathBuf {
        let directory = std::env::temp_dir().join(format!("hyunasf-toolkit-test-{}-{name}", std::process::id()));
        let _ = std::fs::remove_dir_all(&directory);
        directory
    }

    #[test]
    fn settings_file_follows_the_desktop_rules() {
        assert_eq!(settings_file(environment(&[("XDG_CONFIG_HOME", "/xdg"), ("HOME", "/home/u")])), Some(PathBuf::from("/xdg/hyunasf-toolkit/settings.json")));
        assert_eq!(settings_file(environment(&[("HOME", "/home/u")])), Some(PathBuf::from("/home/u/.config/hyunasf-toolkit/settings.json")));
        assert_eq!(settings_file(environment(&[("XDG_CONFIG_HOME", "relative"), ("HOME", "/home/u")])), Some(PathBuf::from("/home/u/.config/hyunasf-toolkit/settings.json")));
        assert_eq!(settings_file(environment(&[])), None);
    }

    #[test]
    fn settings_round_trip_through_the_file() {
        let directory = scratch_directory("round-trip");
        let file = directory.join("nested/settings.json");
        let mut form = FormValues::default();
        form.set("kind", ArgumentValue::Text("item".to_string()));
        let settings = Settings {
            repository_root: "/depo".to_string(),
            theme: ThemeChoice::Dark,
            language: Some("de".to_string()),
            last_command: vec!["proto".to_string(), "list".to_string()],
            remembered_arguments: BTreeMap::from([("proto list".to_string(), form)]),
            last_page: "items".to_string(),
            recent_entries: vec![RecentEntry { kind: RecentKind::Mob, vnum: 101 }],
            item_filters: ItemFilters { level: Some((30, 75)), classes: [CharacterClass::Ninja].into(), droppable: TriState::Yes, ..ItemFilters::default() },
            mob_filters: MobFilters { ranks: ["BOSS".to_string()].into(), ..MobFilters::default() },
            filter_panel_open: Some(false),
            menu_expanded: Some(false),
        };
        settings.save(&file).unwrap();
        assert_eq!(Settings::load(&file), settings);
        assert!(!file.with_extension("json.new").exists());
        std::fs::remove_dir_all(&directory).unwrap();
    }

    #[test]
    fn missing_broken_or_older_files_give_defaults() {
        let directory = scratch_directory("broken");
        std::fs::create_dir_all(&directory).unwrap();
        assert_eq!(Settings::load(&directory.join("missing.json")), Settings::default());
        let broken = directory.join("broken.json");
        std::fs::write(&broken, "{ not json").unwrap();
        assert_eq!(Settings::load(&broken), Settings::default());
        let partial = directory.join("partial.json");
        std::fs::write(&partial, r#"{"repository_root": "/depo", "unknown_field": 1}"#).unwrap();
        assert_eq!(Settings::load(&partial).repository_root, "/depo");
        std::fs::remove_dir_all(&directory).unwrap();
    }

    #[test]
    fn recent_entries_are_unique_newest_first_and_limited() {
        let mut settings = Settings::default();
        for vnum in 0..20 {
            settings.remember_recent(RecentEntry { kind: RecentKind::Item, vnum });
        }
        settings.remember_recent(RecentEntry { kind: RecentKind::Item, vnum: 15 });
        assert_eq!(settings.recent_entries.len(), RECENT_ENTRY_LIMIT);
        assert_eq!(settings.recent_entries[0].vnum, 15);
        assert_eq!(settings.recent_entries.iter().filter(|entry| entry.vnum == 15).count(), 1);
    }

    #[test]
    fn empty_repository_root_means_automatic() {
        assert_eq!(Settings::default().repository_override(), None);
        assert_eq!(Settings { repository_root: "  ".to_string(), ..Settings::default() }.repository_override(), None);
        assert_eq!(Settings { repository_root: " /depo ".to_string(), ..Settings::default() }.repository_override(), Some("/depo"));
    }
}
