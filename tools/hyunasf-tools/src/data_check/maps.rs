//! Checks of `locale/map/`: the map list (`index`), each map's `Setting.txt` / `Town.txt` and its spawn files
//! (`regen.txt`, `npc.txt`, `boss.txt`, `stone.txt`).
//!
//! The rules are the Rust server's:
//! * `hyunasf_game_service::map_regions::MapRegions::load`: an `index` line is `<map index> <folder>`; a map whose
//!   `Setting.txt` or `Town.txt` is missing (exact spelling) or whose `MapSize` / `CellScale` is 0 is skipped; the map
//!   at a world position is the *first* region containing it, so overlapping regions hide each other;
//! * `spawn_rules::parse_spawn_file` + `spawn_planner`: a spawn line has 11 fields
//!   (`type cx cy sx sy z dir time percent count vnum`), lines that do not parse are skipped, `m` names a mob, `g` a
//!   `group.txt` group, `r` a `group_group.txt` group; unknown vnums spawn nothing. `e` / `s` lines are read but the
//!   Rust server does not spawn them yet.
//!
//! [`MapSummary`] (one map's settings and spawn counts) is shared with `map-info`.

use std::collections::{BTreeMap, BTreeSet};

use hyunasf_game_service::spawn_rules::{SpawnKind, SpawnRule, parse_spawn_file};
use serde::Serialize;

use super::{DataCheck, DataSet, MapFolder, issue};
use crate::issues::{Issue, Severity};

/// The spawn files the server reads from every map folder (`world_population::SPAWN_FILES`).
pub const SPAWN_FILES: [&str; 4] = ["regen.txt", "npc.txt", "boss.txt", "stone.txt"];
/// World units per metre (spawn coordinates and `Town.txt` are metres).
const UNITS_PER_METER: i64 = 100;
/// Cells per map block (`MapSize` counts blocks of 128 x 128 cells).
const CELLS_PER_BLOCK: i64 = 128;

/// A world rectangle `(start_x, start_y, end_x, end_y)`, end exclusive.
type WorldRectangle = (i64, i64, i64, i64);

/// One line of `index`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct MapIndexEntry {
    pub line: usize,
    pub map_index: i32,
    pub folder: String,
}

/// Reads `index` like `MapRegions::load`; returns the entries and the lines the server warns about.
pub fn parse_map_index(text: &str) -> (Vec<MapIndexEntry>, Vec<usize>) {
    let mut entries = Vec::new();
    let mut unreadable = Vec::new();
    for (position, line) in text.lines().enumerate() {
        let line = line.trim_end();
        if line.is_empty() || line.starts_with('/') || line.starts_with('#') {
            continue;
        }
        let mut tokens = line.split_whitespace();
        match (tokens.next().map(str::parse::<i32>), tokens.next()) {
            (Some(Ok(map_index)), Some(folder)) => entries.push(MapIndexEntry { line: position + 1, map_index, folder: folder.to_string() }),
            _ if line.len() > 2 => unreadable.push(position + 1),
            _ => {}
        }
    }
    (entries, unreadable)
}

/// The values of `Setting.txt` the server uses (`region_from_files`).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize)]
pub struct MapSettings {
    /// Size in blocks.
    pub width: i32,
    pub height: i32,
    /// World position of the map origin.
    pub base_x: i32,
    pub base_y: i32,
    pub cell_scale: i32,
}

impl MapSettings {
    /// Reads the keys case insensitively; a missing or non numeric value is 0 (like the server).
    pub fn parse(text: &str) -> Self {
        let mut settings = Self::default();
        for line in text.lines() {
            let mut tokens = line.split_whitespace();
            let Some(command) = tokens.next() else { continue };
            let mut numbers = tokens.map(|token| token.parse::<i32>().unwrap_or(0));
            let mut next = || numbers.next().unwrap_or(0);
            match command.to_ascii_lowercase().as_str() {
                "mapsize" => (settings.width, settings.height) = (next(), next()),
                "baseposition" => (settings.base_x, settings.base_y) = (next(), next()),
                "cellscale" => settings.cell_scale = next(),
                _ => {}
            }
        }
        settings
    }

    /// Whether the server loads the map with these settings.
    pub fn is_usable(&self) -> bool {
        !(self.width == 0 && self.height == 0) && self.cell_scale != 0
    }

    /// Size in metres (the unit of spawn and town coordinates).
    pub fn size_in_meters(&self) -> (i64, i64) {
        let cells_to_meters = |blocks: i32| i64::from(blocks) * CELLS_PER_BLOCK * i64::from(self.cell_scale) / UNITS_PER_METER;
        (cells_to_meters(self.width), cells_to_meters(self.height))
    }

    /// The world rectangle `(start_x, start_y, end_x, end_y)`, end exclusive.
    pub fn world_rectangle(&self) -> WorldRectangle {
        let block_units = CELLS_PER_BLOCK * i64::from(self.cell_scale);
        let (start_x, start_y) = (i64::from(self.base_x), i64::from(self.base_y));
        (start_x, start_y, start_x + block_units * i64::from(self.width), start_y + block_units * i64::from(self.height))
    }
}

/// One spawn line with its file and line number.
#[derive(Debug, Clone)]
pub struct LocatedSpawnRule {
    pub file: &'static str,
    pub line: usize,
    pub rule: SpawnRule,
}

/// Reads one spawn file line by line (with the server's parser) so each rule and each skipped line keeps its number.
pub fn parse_spawn_lines(file: &'static str, text: &str) -> (Vec<LocatedSpawnRule>, Vec<usize>) {
    let mut rules = Vec::new();
    let mut skipped = Vec::new();
    for (position, line) in text.lines().enumerate() {
        let (mut parsed, unread) = parse_spawn_file(line, (0, 0));
        if let Some(rule) = parsed.pop() {
            rules.push(LocatedSpawnRule { file, line: position + 1, rule });
        } else if !unread.is_empty() {
            skipped.push(position + 1);
        }
    }
    (rules, skipped)
}

/// Spawn rule center and half size in metres (the parser stores world units relative to the map base).
fn rule_area_in_meters(rule: &SpawnRule) -> (i64, i64, i64, i64) {
    let area = &rule.area;
    (i64::from(area.min_x) / UNITS_PER_METER, i64::from(area.min_y) / UNITS_PER_METER, i64::from(area.max_x) / UNITS_PER_METER, i64::from(area.max_y) / UNITS_PER_METER)
}

fn decode(bytes: &[u8]) -> String {
    bytes.iter().map(|byte| char::from(*byte)).collect()
}

/// A short description of one map folder (`map-info`).
#[derive(Debug, Clone, Default, Serialize)]
pub struct MapSummary {
    pub folder: String,
    /// Map indices `index` gives this folder.
    pub map_indices: Vec<i32>,
    pub settings: Option<MapSettings>,
    pub size_in_meters: Option<(i64, i64)>,
    pub town_positions: Vec<(i64, i64)>,
    /// Spawn file -> number of rules by type letter.
    pub rules_per_file: BTreeMap<String, BTreeMap<String, usize>>,
    /// Distinct mob vnums of `m` rules.
    pub monster_vnums: BTreeSet<u32>,
    pub group_vnums: BTreeSet<u32>,
    pub group_group_vnums: BTreeSet<u32>,
    /// Sizes of files not read as text (`server_attr`).
    pub binary_files: BTreeMap<String, u64>,
    pub other_files: Vec<String>,
}

fn kind_letter(kind: SpawnKind) -> &'static str {
    match kind {
        SpawnKind::Monster => "m",
        SpawnKind::Group => "g",
        SpawnKind::GroupGroup => "r",
        SpawnKind::Exception => "e",
        SpawnKind::Anywhere => "s",
    }
}

/// Summarizes one folder.
pub fn summarize_map(folder: &MapFolder, index_entries: &[MapIndexEntry]) -> MapSummary {
    let mut summary = MapSummary {
        folder: folder.name.clone(),
        map_indices: index_entries.iter().filter(|entry| entry.folder == folder.name).map(|entry| entry.map_index).collect(),
        binary_files: folder.binary_sizes.clone(),
        ..MapSummary::default()
    };
    if let Some(setting) = folder.files.get("Setting.txt") {
        let settings = MapSettings::parse(&decode(setting));
        summary.size_in_meters = Some(settings.size_in_meters());
        summary.settings = Some(settings);
    }
    if let Some(town) = folder.files.get("Town.txt") {
        let numbers: Vec<i64> = decode(town).split_whitespace().filter_map(|token| token.parse().ok()).collect();
        summary.town_positions = numbers.as_chunks::<2>().0.iter().map(|[x, y]| (*x, *y)).collect();
    }
    for file in SPAWN_FILES {
        let Some(bytes) = folder.files.get(file) else { continue };
        let (rules, _) = parse_spawn_lines(file, &decode(bytes));
        let counts = summary.rules_per_file.entry(file.to_string()).or_default();
        for located in rules {
            *counts.entry(kind_letter(located.rule.kind).to_string()).or_default() += 1;
            let target = match located.rule.kind {
                SpawnKind::Monster => &mut summary.monster_vnums,
                SpawnKind::Group => &mut summary.group_vnums,
                SpawnKind::GroupGroup => &mut summary.group_group_vnums,
                SpawnKind::Exception | SpawnKind::Anywhere => continue,
            };
            target.insert(located.rule.vnum);
        }
    }
    summary.other_files = folder.files.keys().filter(|name| !SPAWN_FILES.contains(&name.as_str()) && *name != "Setting.txt" && *name != "Town.txt").cloned().collect();
    summary
}

/// The map checks.
pub struct MapCheck;

const INDEX_FILE: &str = "map/index";

impl DataCheck for MapCheck {
    fn name(&self) -> &'static str {
        "maps"
    }

    fn description(&self) -> &'static str {
        "map/: index, Setting.txt, Town.txt, bölge çakışması, spawn dosyaları (regen/npc/boss/stone)"
    }

    fn locale_files(&self) -> &'static [&'static str] {
        &["group.txt", "group_group.txt"]
    }

    fn reads_maps(&self) -> bool {
        true
    }

    fn check(&self, data: &DataSet) -> Vec<Issue> {
        let mut issues = Vec::new();
        let Some(index_text) = data.map_index.as_deref() else {
            issues.push(issue(Severity::Error, INDEX_FILE, 0, "dosya yok: sunucu hiçbir haritayı yükleyemez"));
            return issues;
        };
        let (entries, unreadable) = parse_map_index(index_text);
        for line in unreadable {
            issues.push(issue(Severity::Warning, INDEX_FILE, line, "satır okunamadı (beklenen: '<harita numarası> <klasör>'), atlanır"));
        }
        let folders: BTreeMap<&str, &MapFolder> = data.maps.iter().map(|folder| (folder.name.as_str(), folder)).collect();
        let mut first_line_of_index: BTreeMap<i32, usize> = BTreeMap::new();
        let mut loaded_regions: Vec<(&MapIndexEntry, WorldRectangle)> = Vec::new();
        for entry in &entries {
            if let Some(first_line) = first_line_of_index.get(&entry.map_index) {
                issues.push(issue(Severity::Error, INDEX_FILE, entry.line, format!("harita numarası {} {}. satırda da var; sunucu ilkini kullanır", entry.map_index, first_line)));
                continue;
            }
            first_line_of_index.insert(entry.map_index, entry.line);
            let Some(folder) = folders.get(entry.folder.as_str()) else {
                issues.push(issue(Severity::Error, INDEX_FILE, entry.line, format!("'{}' klasörü yok; harita yüklenmez", entry.folder)));
                continue;
            };
            if let Some(region) = check_map_folder(folder, data, &mut issues) {
                loaded_regions.push((entry, region));
            }
        }
        check_overlaps(&loaded_regions, &mut issues);
        let listed: BTreeSet<&str> = entries.iter().map(|entry| entry.folder.as_str()).collect();
        for folder in &data.maps {
            if !listed.contains(folder.name.as_str()) && folder.files.keys().any(|name| SPAWN_FILES.contains(&name.as_str()) || name == "Setting.txt") {
                issues.push(issue(Severity::Info, &format!("map/{}", folder.name), 0, "index'te yok; sunucu bu klasörü okumaz"));
            }
        }
        issues
    }
}

/// Checks one listed map; returns its world rectangle when the server loads it.
fn check_map_folder(folder: &MapFolder, data: &DataSet, issues: &mut Vec<Issue>) -> Option<WorldRectangle> {
    let folder_path = format!("map/{}", folder.name);
    let mut missing = Vec::new();
    for required in ["Setting.txt", "Town.txt"] {
        if !folder.files.contains_key(required) {
            let other_case = folder.files.keys().find(|name| name.eq_ignore_ascii_case(required));
            missing.push(match other_case {
                Some(found) => format!("{required} (yalnız '{found}' var; Linux'ta büyük/küçük harf önemli)"),
                None => required.to_string(),
            });
        }
    }
    if !missing.is_empty() {
        issues.push(issue(Severity::Error, &folder_path, 0, format!("eksik dosya: {}; harita yüklenmez", missing.join(", "))));
        return None;
    }
    let settings = MapSettings::parse(&decode(&folder.files["Setting.txt"]));
    if !settings.is_usable() {
        issues.push(issue(Severity::Error, &format!("{folder_path}/Setting.txt"), 0, "MapSize ya da CellScale 0 / eksik; harita yüklenmez"));
        return None;
    }
    let (width_meters, height_meters) = settings.size_in_meters();
    let inside = |x: i64, y: i64| (0..=width_meters).contains(&x) && (0..=height_meters).contains(&y);
    let town_numbers: Vec<i64> = decode(&folder.files["Town.txt"]).split_whitespace().map(|token| token.parse().unwrap_or(0)).collect();
    match town_numbers.as_slice() {
        [x, y, ..] if !inside(*x, *y) => issues.push(issue(
            Severity::Warning,
            &format!("{folder_path}/Town.txt"),
            1,
            format!("şehir konumu ({x}, {y}) haritanın dışında (harita {width_meters} x {height_meters} m)"),
        )),
        [_, _, ..] => {}
        _ => issues.push(issue(Severity::Warning, &format!("{folder_path}/Town.txt"), 0, "şehir konumu yok; oyuncular haritanın köşesinde (0, 0) doğar")),
    }
    for file in SPAWN_FILES {
        let Some(bytes) = folder.files.get(file) else { continue };
        let file_path = format!("{folder_path}/{file}");
        let (rules, skipped) = parse_spawn_lines(file, &decode(bytes));
        for line in skipped {
            issues.push(issue(Severity::Warning, &file_path, line, "spawn satırı okunamadı (11 alan: tür cx cy sx sy z yön süre yüzde adet vnum), atlanır"));
        }
        for located in rules {
            check_spawn_rule(&located, &file_path, (width_meters, height_meters), data, issues);
        }
    }
    Some(settings.world_rectangle())
}

fn check_spawn_rule(located: &LocatedSpawnRule, file_path: &str, (width_meters, height_meters): (i64, i64), data: &DataSet, issues: &mut Vec<Issue>) {
    let rule = &located.rule;
    let references = &data.references;
    let unknown = match rule.kind {
        SpawnKind::Monster => references.has_mobs() && !references.mobs.contains(rule.vnum),
        SpawnKind::Group => !references.group_vnums.contains(&rule.vnum),
        SpawnKind::GroupGroup => !references.group_group_vnums.contains(&rule.vnum),
        SpawnKind::Exception | SpawnKind::Anywhere => {
            issues.push(issue(Severity::Info, file_path, located.line, format!("'{}' türü Rust sunucusunda henüz doğurulmuyor", kind_letter(rule.kind))));
            false
        }
    };
    if unknown {
        let what = match rule.kind {
            SpawnKind::Group => "group.txt'te yüklenen bir grup (Vnum + Leader)",
            SpawnKind::GroupGroup => "group_group.txt'te bir grup",
            _ => "mob_proto'da bir canavar",
        };
        issues.push(issue(Severity::Error, file_path, located.line, format!("vnum {} {} değil; hiçbir şey doğmaz", rule.vnum, what)));
    }
    if rule.count == 0 {
        issues.push(issue(Severity::Warning, file_path, located.line, "adet 0; hiçbir şey doğmaz"));
    }
    let (min_x, min_y, max_x, max_y) = rule_area_in_meters(rule);
    let (center_x, center_y) = ((min_x + max_x) / 2, (min_y + max_y) / 2);
    if !(0..=width_meters).contains(&center_x) || !(0..=height_meters).contains(&center_y) {
        issues.push(issue(
            Severity::Warning,
            file_path,
            located.line,
            format!("merkez ({center_x}, {center_y}) haritanın dışında (harita {width_meters} x {height_meters} m); doğamaz"),
        ));
    } else if min_x < 0 || min_y < 0 || max_x > width_meters || max_y > height_meters {
        issues.push(issue(
            Severity::Info,
            file_path,
            located.line,
            format!("alan ({min_x}..{max_x}, {min_y}..{max_y}) harita kenarını aşıyor (harita {width_meters} x {height_meters} m); dışarı düşen denemeler boşa gider"),
        ));
    }
}

/// Two loaded maps whose world rectangles overlap: positions in the overlap belong to the one listed first.
fn check_overlaps(regions: &[(&MapIndexEntry, WorldRectangle)], issues: &mut Vec<Issue>) {
    for (position, (later, later_rectangle)) in regions.iter().enumerate() {
        for (earlier, earlier_rectangle) in &regions[..position] {
            let overlaps = later_rectangle.0 < earlier_rectangle.2 && earlier_rectangle.0 < later_rectangle.2 && later_rectangle.1 < earlier_rectangle.3 && earlier_rectangle.1 < later_rectangle.3;
            if overlaps {
                issues.push(issue(
                    Severity::Warning,
                    INDEX_FILE,
                    later.line,
                    format!("'{}' (harita {}) bölgesi '{}' (harita {}) ile çakışıyor; çakışan yerde sunucu öncekini seçer", later.folder, later.map_index, earlier.folder, earlier.map_index),
                ));
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::data_check::test_support::{data_set, summarize};

    fn folder(name: &str, files: &[(&str, &str)]) -> MapFolder {
        MapFolder { name: name.into(), files: files.iter().map(|(file, text)| (file.to_string(), text.as_bytes().to_vec())).collect(), ..MapFolder::default() }
    }

    const SETTING: &str = "MapSize\t1\t1\nCellScale\t200\nBasePosition\t0\t0\n";

    #[test]
    fn settings_are_read_like_the_server() {
        let settings = MapSettings::parse("mapsize 4 5\nBasePosition 409600 896000\nCellScale\t200\n");
        assert_eq!(settings, MapSettings { width: 4, height: 5, base_x: 409_600, base_y: 896_000, cell_scale: 200 });
        assert_eq!(settings.size_in_meters(), (1024, 1280));
        assert!(!MapSettings::parse("MapSize 4 5").is_usable());
    }

    #[test]
    fn index_and_folders_are_checked() {
        let mut data = data_set(&[("group.txt", "Group a\n{\n\tLeader\tx\t101\n\tVnum\t7\n}\n")]);
        data.map_index = Some("1 good\n2 missing\n1 good\nbroken line\n3 lower\n4 overlap\n".into());
        data.maps = vec![
            folder("good", &[("Setting.txt", SETTING), ("Town.txt", "10 10"), ("regen.txt", "m 10 10 2 2 0 0 1m 100 1 101\ng 10 10 2 2 0 0 1m 100 1 8\nm 300 10 2 2 0 0 1m 100 0 999\nshort line\n")]),
            folder("lower", &[("setting.txt", SETTING), ("Town.txt", "1 1")]),
            folder("overlap", &[("Setting.txt", SETTING), ("Town.txt", "500 1")]),
            folder("unused", &[("Setting.txt", SETTING)]),
        ];
        let found = summarize(&MapCheck.check(&data));
        let expected = [
            (Severity::Warning, "map/index:4", "satır okunamadı"),
            (Severity::Error, "map/index:2", "'missing' klasörü yok"),
            (Severity::Error, "map/index:3", "harita numarası 1 1. satırda da var"),
            (Severity::Error, "map/lower", "yalnız 'setting.txt' var"),
            (Severity::Error, "map/good/regen.txt:2", "vnum 8 group.txt"),
            (Severity::Error, "map/good/regen.txt:3", "vnum 999 mob_proto"),
            (Severity::Warning, "map/good/regen.txt:3", "adet 0"),
            (Severity::Warning, "map/good/regen.txt:3", "merkez (300, 10) haritanın dışında"),
            (Severity::Warning, "map/good/regen.txt:4", "okunamadı"),
            (Severity::Warning, "map/overlap/Town.txt:1", "haritanın dışında"),
            (Severity::Warning, "map/index:6", "çakışıyor"),
            (Severity::Info, "map/unused", "index'te yok"),
        ];
        for (severity, location, fragment) in expected {
            assert!(
                found.iter().any(|(found_severity, found_location, message)| *found_severity == severity && found_location == location && message.contains(fragment)),
                "{location}: {fragment} bulunamadı; bulunanlar: {found:#?}"
            );
        }
        assert_eq!(found.len(), expected.len(), "{found:#?}");
    }

    #[test]
    fn summaries_count_rules() {
        let folder = folder("a", &[("Setting.txt", SETTING), ("Town.txt", "1 2 3 4"), ("npc.txt", "m 1 1 0 0 0 1 1m 100 1 20001\nm 2 2 0 0 0 1 1m 100 1 20001\nr 2 2 1 1 0 0 1m 100 1 5\n")]);
        let summary = summarize_map(&folder, &[MapIndexEntry { line: 1, map_index: 9, folder: "a".into() }]);
        assert_eq!(summary.map_indices, [9]);
        assert_eq!(summary.town_positions, [(1, 2), (3, 4)]);
        assert_eq!(summary.rules_per_file["npc.txt"]["m"], 2);
        assert_eq!(summary.monster_vnums.into_iter().collect::<Vec<_>>(), [20001]);
        assert_eq!(summary.group_group_vnums.into_iter().collect::<Vec<_>>(), [5]);
    }
}
