//! Where the maps lie in the world (original `SECTREE_MANAGER::GetMapIndex` and `LoadMapRegion`).
//!
//! The world is one big coordinate plane; every map covers a rectangle of it. A character is stored with world
//! coordinates, so the map index (and with it the core hosting the character) follows from where it stands. Only a
//! private copy of a map ([`crate::map_instances`]) has a number of its own that the place does not tell.

use std::path::Path;

use thiserror::Error;
use tracing::warn;

#[derive(Debug, Error)]
pub enum MapRegionError {
    #[error("cannot read {path}: {source}")]
    Unreadable { path: String, source: std::io::Error },
}

/// The area of one map.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MapRegion {
    pub index: i32,
    pub name: String,
    pub start_x: i32,
    pub start_y: i32,
    pub end_x: i32,
    pub end_y: i32,
    /// Where a character appears after dying in town (base position plus the town offset, in centimetres).
    pub spawn: (i32, i32),
}

/// How many private copies one map can have; their numbers start at the map index times this (original
/// `CreatePrivateMap`).
pub const INSTANCES_PER_MAP: i32 = 10_000;

/// Whether the number is that of a private copy of a map.
pub fn is_instance(map_index: i32) -> bool {
    map_index >= INSTANCES_PER_MAP
}

/// The map itself, or the map this is a private copy of.
pub fn base_map(map_index: i32) -> i32 {
    if is_instance(map_index) { map_index / INSTANCES_PER_MAP } else { map_index }
}

/// Where something stands: private copies of a map share its coordinates, so the map belongs to the place.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MapPlace {
    pub map_index: i32,
    pub x: i32,
    pub y: i32,
}

/// The empire whose land the map is, 0 for neutral ground (original `GetEmpireFromMapIndex`).
pub fn empire_of_map(map_index: i32) -> u8 {
    match base_map(map_index) {
        1..=20 | 184 | 185 | 190 => 1,
        21..=40 | 186 | 187 | 191 => 2,
        41..=60 | 188 | 189 | 192 => 3,
        _ => 0,
    }
}

#[derive(Default)]
pub struct MapRegions {
    regions: Vec<MapRegion>,
}

impl MapRegions {
    pub fn new(regions: Vec<MapRegion>) -> Self {
        Self { regions }
    }

    /// Loads `index` (lines of `<map index> <map name>`) and the `Setting.txt` / `Town.txt` of every map in it.
    /// A map whose files are missing is skipped with a warning.
    pub fn load(map_dir: &Path) -> Result<Self, MapRegionError> {
        let index_path = map_dir.join("index");
        let index = std::fs::read_to_string(&index_path).map_err(|source| MapRegionError::Unreadable { path: index_path.display().to_string(), source })?;
        let mut regions = Vec::new();
        for line in index.lines().map(str::trim_end) {
            if line.is_empty() || line.starts_with('/') || line.starts_with('#') {
                continue;
            }
            let mut tokens = line.split_whitespace();
            let (Some(Ok(map_index)), Some(name)) = (tokens.next().map(str::parse::<i32>), tokens.next()) else {
                if line.len() > 2 {
                    warn!(line, "cannot read the map index line");
                }
                continue;
            };
            let directory = map_dir.join(name);
            // Directory names may differ in case from the index (the original ran on a case sensitive file system
            // with exactly these names), so the files are found as given.
            let (Ok(setting), Ok(town)) = (std::fs::read_to_string(directory.join("Setting.txt")), std::fs::read_to_string(directory.join("Town.txt"))) else {
                warn!(map = name, "map files are missing, the map is skipped");
                continue;
            };
            match region_from_files(map_index, name, &setting, &town) {
                Some(region) => regions.push(region),
                None => warn!(map = name, "invalid map settings, the map is skipped"),
            }
        }
        Ok(Self { regions })
    }

    /// Map index of the map that contains this world position; 0 when no map does.
    pub fn map_index_at(&self, x: i32, y: i32) -> i32 {
        self.regions.iter().find(|region| x >= region.start_x && y >= region.start_y && x < region.end_x && y < region.end_y).map_or(0, |region| region.index)
    }

    /// The map that contains this world position.
    pub fn region_containing(&self, x: i32, y: i32) -> Option<&MapRegion> {
        self.regions.iter().find(|region| x >= region.start_x && y >= region.start_y && x < region.end_x && y < region.end_y)
    }

    /// The area of a map; a private copy covers the area of its map.
    pub fn region(&self, map_index: i32) -> Option<&MapRegion> {
        self.regions.iter().find(|region| region.index == base_map(map_index))
    }

    /// The map a character is on after a step to this position. Nobody walks out of a private copy: it is left by a warp
    /// only, whatever place the client reports.
    pub fn map_after_step(&self, current_map: i32, x: i32, y: i32) -> i32 {
        if is_instance(current_map) { current_map } else { self.map_index_at(x, y) }
    }

    /// The map of a stored place: the private copy it was stored in when the position lies on that map, otherwise the map
    /// that contains the position.
    pub fn map_of_stored_place(&self, stored_map: i32, x: i32, y: i32) -> i32 {
        let map_index = self.map_index_at(x, y);
        if is_instance(stored_map) && base_map(stored_map) == map_index { stored_map } else { map_index }
    }

    pub fn len(&self) -> usize {
        self.regions.len()
    }

    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }
}

/// Reads the settings of one map; `None` when the size or the cell scale is missing.
fn region_from_files(index: i32, name: &str, setting: &str, town: &str) -> Option<MapRegion> {
    let (mut width, mut height, mut base_x, mut base_y, mut cell_scale) = (0i32, 0i32, 0i32, 0i32, 0i32);
    for line in setting.lines() {
        let mut tokens = line.split_whitespace();
        let Some(command) = tokens.next() else { continue };
        let mut numbers = tokens.map(|token| token.parse::<i32>().unwrap_or(0));
        match command.to_ascii_lowercase().as_str() {
            "mapsize" => (width, height) = (numbers.next().unwrap_or(0), numbers.next().unwrap_or(0)),
            "baseposition" => (base_x, base_y) = (numbers.next().unwrap_or(0), numbers.next().unwrap_or(0)),
            "cellscale" => cell_scale = numbers.next().unwrap_or(0),
            _ => {}
        }
    }
    if (width == 0 && height == 0) || cell_scale == 0 {
        return None;
    }
    // `Town.txt` starts with the town position in metres relative to the map origin.
    let mut town_numbers = town.split_whitespace().map(|token| token.parse::<i32>().unwrap_or(0));
    let (town_x, town_y) = (town_numbers.next().unwrap_or(0), town_numbers.next().unwrap_or(0));
    Some(MapRegion {
        index,
        name: name.to_string(),
        start_x: base_x,
        start_y: base_y,
        end_x: base_x + cell_scale * 128 * width,
        end_y: base_y + cell_scale * 128 * height,
        spawn: (base_x + town_x * 100, base_y + town_y * 100),
    })
}

#[cfg(test)]
#[path = "../../../tests/unit/game/map_regions.rs"]
mod tests;
