//! The effect readers against the client packs (silently skipped without them). Report:
//! `cargo test --release -p hyunasf-assets every_effect_file_in_the_packs -- --ignored --nocapture`.

use std::collections::{BTreeMap, BTreeSet};

use super::client_effect_table::{CLIENT_EFFECTS, CLIENT_FLY_EFFECTS};
use super::effect_data::EffectData;
use super::effect_mesh::EffectMeshFile;
use super::effect_usage::EffectUsageIndex;
use super::fly_data::FlyData;
use crate::client_pack::PackCollection;
use crate::formats::motion::motion_data::{MotionData, normalize_script_path};
use crate::formats::test_packs::{all_paths, packs, paths_ending_with};

fn effects(packs: &PackCollection, paths: &BTreeSet<String>) -> (Vec<(String, EffectData)>, Vec<String>) {
    let mut parsed = Vec::new();
    let mut failures = Vec::new();
    for path in paths_ending_with(paths, ".mse") {
        match packs.read(path).map_err(|error| error.to_string()).and_then(|data| EffectData::parse(&data, path).map_err(|error| error.to_string())) {
            Ok(effect) => parsed.push((path.clone(), effect)),
            Err(error) => failures.push(format!("{path}: {error}")),
        }
    }
    (parsed, failures)
}

#[test]
fn every_effect_script_is_read() {
    let Some(packs) = packs() else { return };
    let paths = all_paths(&packs);
    let (effects, failures) = effects(&packs, &paths);
    assert!(effects.len() > 3000);
    assert!(failures.is_empty(), "{failures:#?}");
    let elements: usize = effects.iter().map(|(_, effect)| effect.particles.len() + effect.meshes.len()).sum();
    let unreadable: usize = effects.iter().map(|(_, effect)| effect.unreadable_elements.len()).sum();
    assert!(unreadable * 100 <= elements, "{unreadable} of {elements} elements unreadable");
    // Particle textures and effect meshes are found in the packs.
    let textures: Vec<&String> = effects.iter().flat_map(|(_, effect)| effect.particles.iter().flat_map(|particle| &particle.particle.texture_files)).collect();
    let found = textures.iter().filter(|texture| paths.contains(texture.as_str())).count();
    assert!(found * 100 >= textures.len() * 90, "{found} of {} particle textures found", textures.len());
    let meshes: Vec<&String> = effects.iter().flat_map(|(_, effect)| effect.meshes.iter().map(|mesh| &mesh.mesh_file)).collect();
    let meshes_found = meshes.iter().filter(|mesh| paths.contains(mesh.as_str())).count();
    assert!(meshes_found * 100 >= meshes.len() * 90, "{meshes_found} of {} effect meshes found", meshes.len());
}

#[test]
fn every_effect_mesh_is_read() {
    let Some(packs) = packs() else { return };
    let paths = all_paths(&packs);
    let (mut read, mut failures) = (0, Vec::new());
    for path in paths_ending_with(&paths, ".mde") {
        match packs.read(path).map_err(|error| error.to_string()).and_then(|data| EffectMeshFile::parse(&data).map_err(|error| error.to_string())) {
            Ok(_) => read += 1,
            Err(error) => failures.push(format!("{path}: {error}")),
        }
    }
    assert!(read > 900, "{read}");
    // Three files of the packs are damaged: they do not begin with a header the old client knows either.
    const DAMAGED: [&str; 3] = ["/pattern1.mde", "/pattern1_glow1.mde", "/statue1_glow1_1.mde"];
    failures.retain(|failure| !DAMAGED.iter().any(|name| failure.contains(name)));
    assert!(failures.is_empty(), "{failures:#?}");
}

#[test]
fn fly_scripts_and_client_tables_resolve() {
    let Some(packs) = packs() else { return };
    let paths = all_paths(&packs);
    let mut failures = Vec::new();
    for path in paths_ending_with(&paths, ".msf") {
        if let Err(error) = packs.read(path).map_err(|error| error.to_string()).and_then(|data| FlyData::parse(&data, path).map_err(|error| error.to_string())) {
            failures.push(format!("{path}: {error}"));
        }
    }
    assert!(failures.is_empty(), "{failures:#?}");
    let missing: Vec<_> = CLIENT_EFFECTS.iter().map(|effect| effect.effect_file).chain(CLIENT_FLY_EFFECTS.iter().map(|fly| fly.fly_file)).filter(|file| !paths.contains(&normalize_script_path(file))).collect();
    assert!(missing.len() * 10 <= CLIENT_EFFECTS.len(), "{} client table files missing: {missing:?}", missing.len());
}

#[test]
#[ignore]
fn every_effect_file_in_the_packs() {
    let Some(packs) = packs() else { return };
    let paths = all_paths(&packs);
    let (effects, failures) = effects(&packs, &paths);
    let mut reasons: BTreeMap<String, usize> = BTreeMap::new();
    for reason in effects.iter().flat_map(|(_, effect)| &effect.unreadable_elements) {
        *reasons.entry(reason.clone()).or_default() += 1;
    }
    let (particles, meshes, lights): (usize, usize, usize) = effects.iter().fold((0, 0, 0), |(particles, meshes, lights), (_, effect)| (particles + effect.particles.len(), meshes + effect.meshes.len(), lights + effect.lights.len()));
    println!(".mse: {} okundu, {} okunamadı; parçacık {particles}, mesh {meshes}, ışık {lights}; okunamayan öğe: {reasons:?}", effects.len(), failures.len());
    let mut billboard_types: BTreeMap<u8, BTreeSet<&str>> = BTreeMap::new();
    for (path, effect) in &effects {
        effect.meshes.iter().flat_map(|mesh| &mesh.elements).for_each(|element| _ = billboard_types.entry(element.billboard_type).or_default().insert(path));
    }
    for (billboard_type, paths) in &billboard_types {
        println!("mesh yönelme türü {billboard_type}: {} efekt (ör. {:?})", paths.len(), paths.iter().take(6).collect::<Vec<_>>());
    }
    let mut index = EffectUsageIndex::with_client_tables();
    for path in paths_ending_with(&paths, ".msa") {
        if let Ok(motion) = packs.read(path).map_err(|error| error.to_string()).and_then(|data| MotionData::parse(&data).map_err(|error| error.to_string())) {
            index.add_motion(path, &motion);
        }
    }
    for path in paths_ending_with(&paths, ".msf") {
        if let Ok(fly) = packs.read(path).map_err(|error| error.to_string()).and_then(|data| FlyData::parse(&data, path).map_err(|error| error.to_string())) {
            index.add_fly(path, &fly);
        }
    }
    let referenced_missing: Vec<&str> = index.iter().map(|(file, _)| file).filter(|file| !paths.contains(*file)).collect();
    println!("kullanım dizini: {} efekt/uçan dosya; paketlerde olmayan: {} (ör. {:?})", index.len(), referenced_missing.len(), &referenced_missing[..referenced_missing.len().min(8)]);
}
