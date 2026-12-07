//! The terrain readers against the maps in the client packs. Every test returns silently when the client is not in
//! the repository (`extern/Source/Gelismis_Nidavelir2/Client/Client/pack`, not committed).
//!
//! The full scan of every map is slow in a debug build; run it with
//! `cargo test --release -p hyunasf-assets every_map_in_the_packs -- --ignored --nocapture`.

use std::collections::{BTreeMap, BTreeSet};

use super::environment::Environment;
use super::map::TerrainMap;
use super::property::{ObjectProperty, PropertyKind};
use crate::client_pack::PackCollection;
use crate::formats::test_packs::{all_paths, packs};

/// The folder names of every map: folders holding a `setting.txt`, at the top (`metin2_map_a1`) or nested
/// (`season1/metin2_map_sungzi`).
fn map_names(paths: &BTreeSet<String>) -> Vec<String> {
    paths.iter().filter_map(|path| path.strip_suffix("/setting.txt")).filter(|name| super::parse_block_directory_name(name.rsplit('/').next().unwrap_or(name)).is_none()).map(str::to_owned).collect()
}

fn load(packs: &PackCollection, name: &str) -> Result<TerrainMap, super::TerrainError> {
    TerrainMap::load(name, |path| packs.read(path).ok())
}

#[test]
fn the_first_village_is_read_completely() {
    let Some(packs) = packs() else { return };
    let map = load(&packs, "metin2_map_a1").unwrap();
    assert_eq!((map.setting.block_count_x, map.setting.block_count_y), (4, 5));
    assert_eq!(map.setting.base_position, (409_600, 896_000));
    assert_eq!(map.missing_block_count(), 0);
    assert!(map.texture_set.as_ref().unwrap().texture_count() >= 10);
    assert!(map.environment.is_some(), "{:?}", map.problems);
    assert!(map.monster_areas.client_monster_areas().count() > 10, "the village's regen.txt has monster areas");

    // Every height is a finite number within the range a u16 times the height scale allows.
    let maximum = f32::from(u16::MAX) * map.setting.height_scale;
    let (world_x, world_y) = map.setting.world_size();
    for step_y in 0..=40 {
        for step_x in 0..=40 {
            let (x, y) = (world_x as f32 * step_x as f32 / 40.0, world_y as f32 * step_y as f32 / 40.0);
            let height = map.height_at(x, y).unwrap();
            assert!(height.is_finite() && (0.0..=maximum).contains(&height), "({x}, {y}): {height}");
        }
    }

    // The village has blocked tiles (walls, houses), water and placed objects with known properties.
    let blocks: Vec<_> = map.blocks().collect();
    assert!(blocks.iter().any(|block| { block.attribute_map.values().iter().any(|value| value & 1 != 0) }));
    assert!(blocks.iter().any(|block| block.water_map.has_water()));
    let object_count: usize = blocks.iter().map(|block| block.area_data.objects.len()).sum();
    assert!(object_count > 100, "{object_count} objects");

    // Objects stand on the ground: their z is close to the terrain height below them (render space y is negated).
    let mut near_ground = 0;
    let mut checked = 0;
    for object in blocks.iter().flat_map(|block| &block.area_data.objects).take(500) {
        let [x, y, z] = object.position;
        if let Some(ground) = map.height_at(x, -y) {
            checked += 1;
            if (z - ground).abs() < 500.0 {
                near_ground += 1;
            }
        }
    }
    assert!(near_ground * 10 >= checked * 8, "{near_ground} of {checked} objects near the ground");
}

#[test]
fn placed_objects_resolve_to_property_files() {
    let Some(packs) = packs() else { return };
    let paths = all_paths(&packs);
    let mut properties = BTreeMap::new();
    let mut unreadable = 0;
    for path in paths.iter().filter(|path| path.starts_with("property/") && path.len() > 4 && path[path.len() - 4..].starts_with(".pr")) {
        match packs.read(path).map_err(|error| error.to_string()).and_then(|data| ObjectProperty::parse(&data).map_err(|error| error.to_string())) {
            Ok(property) => {
                properties.insert(property.crc, property);
            }
            Err(_) => unreadable += 1,
        }
    }
    assert!(properties.len() > 1000, "{} properties", properties.len());
    assert!(unreadable * 100 <= properties.len(), "{unreadable} unreadable property files");
    let unknown = properties.values().filter(|property| matches!(property.kind, PropertyKind::Unknown { .. })).count();
    assert!(unknown * 100 <= properties.len(), "{unknown} properties of unknown kind");

    let map = load(&packs, "metin2_map_a1").unwrap();
    let objects: Vec<_> = map.blocks().flat_map(|block| &block.area_data.objects).collect();
    let resolved = objects.iter().filter(|object| properties.contains_key(&object.property_crc)).count();
    assert!(resolved * 100 >= objects.len() * 95, "{resolved} of {} objects have a property", objects.len());
}

#[test]
fn every_environment_file_is_read() {
    let Some(packs) = packs() else { return };
    let paths = all_paths(&packs);
    let environment_paths: Vec<_> = paths.iter().filter(|path| path.ends_with(".msenv")).collect();
    assert!(!environment_paths.is_empty());
    let failures: Vec<String> = environment_paths.iter().filter_map(|path| packs.read(path).map_err(|error| error.to_string()).and_then(|data| Environment::parse(&data).map_err(|error| error.to_string())).err().map(|error| format!("{path}: {error}"))).collect();
    assert!(failures.is_empty(), "{} of {} environment files fail: {failures:#?}", failures.len(), environment_paths.len());
}

/// Loads every 15th map (all of them with `--ignored`) and reports what could not be read.
fn scan_maps(stride: usize) {
    let Some(packs) = packs() else { return };
    let paths = all_paths(&packs);
    let names = map_names(&paths);
    assert!(names.len() > 100, "{} maps", names.len());
    let mut failed_maps = Vec::new();
    // Kind -> (count, first example).
    let mut problem_kinds: BTreeMap<String, (usize, String)> = BTreeMap::new();
    let (mut map_count, mut block_count, mut missing_blocks) = (0, 0, 0);
    for name in names.iter().step_by(stride) {
        match load(&packs, name) {
            Ok(map) => {
                map_count += 1;
                block_count += map.blocks().count();
                missing_blocks += map.missing_block_count();
                for problem in &map.problems {
                    // Group by file name and reason: "height.raw: dosya yok".
                    let (path, reason) = problem.split_once(": ").unwrap_or((problem, ""));
                    let file_name = path.rsplit('/').next().unwrap_or(path);
                    let kind = if path.contains(".msenv") {
                        "ortam"
                    } else if path.starts_with("textureset") {
                        "doku seti"
                    } else {
                        file_name
                    };
                    let reason: String = reason.chars().take(40).collect();
                    let entry = problem_kinds.entry(format!("{kind}: {reason}")).or_insert_with(|| (0, problem.clone()));
                    entry.0 += 1;
                }
            }
            Err(error) => failed_maps.push(format!("{name}: {error}")),
        }
    }
    println!("haritalar: {map_count} okundu, {} okunamadı; bloklar: {block_count} yüklendi, {missing_blocks} eksik", failed_maps.len());
    for failure in &failed_maps {
        println!("  okunamayan harita {failure}");
    }
    for (kind, (count, example)) in &problem_kinds {
        println!("  {count:6} × {kind}   (ör. {example})");
    }
    assert!(failed_maps.len() * 20 <= map_count + failed_maps.len(), "too many maps fail: {failed_maps:#?}");
    assert!(block_count > 0);
}

#[test]
fn a_sample_of_the_maps_is_read() {
    scan_maps(15);
}

#[test]
#[ignore = "reads every map in the packs; run with --release"]
fn every_map_in_the_packs() {
    scan_maps(1);
}

#[test]
fn spawn_and_town_files_are_read() {
    use super::spawn_area::{SpawnFile, SpawnKind};
    use super::town::TownPositions;
    use crate::formats::test_packs::paths_ending_with;

    let Some(packs) = packs() else { return };
    let paths = all_paths(&packs);
    let mut kinds: BTreeMap<(SpawnKind, bool), usize> = BTreeMap::new();
    let (mut file_count, mut short_lines, mut without_time) = (0, 0, 0);
    for suffix in ["/regen.txt", "/npc.txt"] {
        for path in paths_ending_with(&paths, suffix) {
            let file = SpawnFile::parse(&packs.read(path).unwrap());
            file_count += 1;
            short_lines += file.short_lines.len();
            for area in &file.areas {
                *kinds.entry((area.kind, area.aggressive)).or_default() += 1;
                without_time += usize::from(area.respawn_seconds.is_none());
            }
        }
    }
    let total: usize = kinds.values().sum();
    println!("regen/npc: {file_count} dosya, {total} satır, kısa satır {short_lines}, süresi okunamayan {without_time}; türler: {kinds:?}");
    assert!(file_count > 150 && total > 30_000, "{file_count} files, {total} lines");
    assert!(short_lines * 1000 <= total, "{short_lines} short lines");
    assert!(without_time * 1000 <= total, "{without_time} lines without a readable respawn time");

    let towns = paths_ending_with(&paths, "/town.txt");
    assert!(!towns.is_empty());
    for path in towns {
        assert!(TownPositions::parse(&packs.read(path).unwrap()).main_position().is_some(), "{path}");
    }
}
