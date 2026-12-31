//! The Granny reader against real models from the client packs. Every test returns silently when the client is not
//! in the repository.

use hyunasf_tools::client_assets::ClientAssets;
use hyunasf_tools::context::DataPaths;
use hyunasf_tools::formats::glob_pattern::glob_matches;
use hyunasf_tools::formats::granny::animation::Animation;
use hyunasf_tools::formats::granny::container::{GrannyFile, SectionCompression};
use hyunasf_tools::formats::granny::model::{Skeleton, StaticModel, texture_pack_path};

fn assets() -> Option<ClientAssets> {
    let directory = DataPaths::built_in().client_pack_directory();
    directory.join("Index").is_file().then(|| ClientAssets::open(&directory, None).unwrap())
}

/// Normals are unit length when decompression and the vertex layout are right. Some exporters leave a part of the
/// vertices without a normal (exactly zero in the file, up to 91 % of a mesh); those say nothing about the reader and
/// are left out of the ratio. A mesh with vertices but no normal at all is a failure: none of the item and monster
/// models is like that, and a reader that misses the normals would look exactly so.
fn check_normals(normals: &[[f32; 3]]) -> Result<(), String> {
    let present: Vec<&[f32; 3]> = normals.iter().filter(|normal| **normal != [0.0; 3]).collect();
    if present.is_empty() && !normals.is_empty() {
        return Err(format!("all {} normals are zero", normals.len()));
    }
    let unit_normals = present.iter().filter(|normal| ((normal[0] * normal[0] + normal[1] * normal[1] + normal[2] * normal[2]).sqrt() - 1.0).abs() < 0.05).count();
    if unit_normals * 10 < present.len() * 9 {
        return Err(format!("normals are not unit length ({unit_normals} of {} that are not zero)", present.len()));
    }
    Ok(())
}

fn assert_sane(model: &StaticModel, path: &str) {
    assert!(!model.meshes.is_empty(), "{path}: no mesh");
    for mesh in &model.meshes {
        assert_eq!(mesh.positions.len(), mesh.normals.len(), "{path}");
        assert_eq!(mesh.positions.len(), mesh.texture_coordinates.len(), "{path}");
        assert!(mesh.indices.iter().all(|index| (*index as usize) < mesh.positions.len()), "{path}");
        assert!(mesh.positions.iter().flatten().all(|value| value.is_finite() && value.abs() < 1.0e6), "{path}: wild coordinates");
        if let Err(problem) = check_normals(&mesh.normals) {
            panic!("{path}: {problem}");
        }
        assert!(mesh.groups.iter().all(|group| group.first_index + group.index_count <= mesh.indices.len()), "{path}");
    }
}

#[test]
fn old_and_new_format_models_are_read() {
    let Some(assets) = assets() else { return };
    // Format revision 6 (Granny 2.4, the original game files): a rigid weapon and a skinned monster.
    let sword_path = "d:/ymir work/item/weapon/00010.gr2";
    let sword_file = GrannyFile::parse(&assets.packs().read(sword_path).unwrap()).unwrap();
    assert_eq!(sword_file.revision, 6);
    let sword = StaticModel::from_file(&sword_file).unwrap();
    assert_sane(&sword, sword_path);
    assert_eq!((sword.vertex_count(), sword.triangle_count()), (558, 422));
    assert!(!sword.meshes[0].skinned);
    let texture = texture_pack_path(sword_path, sword.texture_file_names()[0]);
    assert_eq!(texture, "d:/ymir work/item/weapon/weapon_chogeup_01.dds");
    let image = assets.load_image(&texture).unwrap();
    assert!(image.width >= 64 && image.height >= 64);

    let wolf_path = assets.mob_model_path(102).unwrap();
    let wolf = StaticModel::parse(&assets.packs().read(&wolf_path).unwrap()).unwrap();
    assert_sane(&wolf, &wolf_path);
    assert!(wolf.meshes[0].skinned);
    let (minimum, maximum) = wolf.bounds().unwrap();
    // A wolf is roughly two metres long and one high (units are centimetres, Z is up).
    assert!((maximum[1] - minimum[1]) > 100.0 && (maximum[2] - minimum[2]) < 200.0);

    // Format revision 7 (Granny 2.9+, newer content).
    let newer_path = "d:/ymir work/daimao/portale2/2.gr2";
    if let Ok(bytes) = assets.packs().read(newer_path) {
        let file = GrannyFile::parse(&bytes).unwrap();
        assert_eq!(file.revision, 7);
        assert_sane(&StaticModel::from_file(&file).unwrap(), newer_path);
    }
}

#[test]
fn the_normal_check_skips_missing_normals_only() {
    const UNIT: [f32; 3] = [0.0, 0.6, 0.8];
    const MISSING: [f32; 3] = [0.0; 3];
    const WRONG: [f32; 3] = [12.0, -3.0, 40.0];
    assert!(check_normals(&[UNIT, MISSING, MISSING, MISSING]).is_ok());
    assert!(check_normals(&[MISSING, MISSING]).is_err());
    // Missing normals do not hide wrong ones, and a short normal is wrong, not missing.
    assert!(check_normals(&[UNIT, WRONG, MISSING, MISSING]).is_err());
    assert!(check_normals(&[UNIT, [0.0, 0.001, 0.0], MISSING]).is_err());
}

#[test]
fn a_model_with_missing_normals_is_read() {
    let Some(assets) = assets() else { return };
    // 3860 of the 4869 vertices have no normal in the file.
    let path = "d:/ymir work/item/weapon/kanli_ay_yay.gr2";
    if let Ok(bytes) = assets.packs().read(path) {
        assert_sane(&StaticModel::parse(&bytes).unwrap(), path);
    }
}

#[test]
fn a_sample_of_item_and_monster_models_is_read() {
    let Some(assets) = assets() else { return };
    let mut paths: Vec<String> = Vec::new();
    // Every 40th item model and every 25th mob model: a few hundred files across all packs and exporter versions.
    let mut item_models: Vec<String> = assets.item_table().iter().filter_map(|(vnum, _)| assets.item_model_path(vnum)).collect();
    item_models.sort();
    item_models.dedup();
    paths.extend(item_models.into_iter().step_by(40));
    let mut mob_vnums: Vec<u32> = assets.race_table().vnums().collect();
    mob_vnums.sort_unstable();
    paths.extend(mob_vnums.into_iter().step_by(25).filter_map(|vnum| assets.mob_model_path(vnum)));
    paths.retain(|path| glob_matches("*.gr2", path));
    assert!(paths.len() > 50);

    let mut failures = Vec::new();
    for path in &paths {
        match assets.packs().read(path).map_err(|error| error.to_string()).and_then(|bytes| StaticModel::parse(&bytes).map_err(|error| error.to_string())) {
            Ok(model) if !model.meshes.is_empty() => assert_sane(&model, path),
            Ok(_) => failures.push(format!("{path}: no mesh")),
            Err(error) => failures.push(format!("{path}: {error}")),
        }
    }
    eprintln!("{} models read, {} unreadable: {:?}", paths.len() - failures.len(), failures.len(), &failures[..failures.len().min(8)]);
    assert!(failures.len() * 20 <= paths.len(), "{} of {} models fail: {:?}", failures.len(), paths.len(), &failures[..failures.len().min(8)]);
}

#[test]
fn bitknit_and_64_bit_models_are_read() {
    let Some(assets) = assets() else { return };
    // Granny 2.11 exporter, BitKnit 2 sections and compressed fix-up tables. The weapon is in one pack only, so the
    // order in which the client resolves duplicate paths cannot swap it for a copy with another compression.
    for path in ["d:/ymir work/npc/blacksmith/blacksmith.gr2", "d:/ymir work/item/weapon/wicked snake/sword.gr2"] {
        let file = GrannyFile::parse(&assets.packs().read(path).unwrap()).unwrap();
        assert!(file.sections.iter().any(|section| section.compression == SectionCompression::BitKnit2), "{path}");
        assert_sane(&StaticModel::from_file(&file).unwrap(), path);
    }
    let blacksmith = StaticModel::parse(&assets.packs().read("d:/ymir work/npc/blacksmith/blacksmith.gr2").unwrap()).unwrap();
    assert_eq!((blacksmith.vertex_count(), blacksmith.triangle_count()), (2533, 1948));
    // 64 bit pointers (revision 7).
    let barrel_path = "d:/ymir work/monster/halloween_barrel/halloween_barrel.gr2";
    if let Ok(bytes) = assets.packs().read(barrel_path) {
        let file = GrannyFile::parse(&bytes).unwrap();
        assert_eq!(file.pointer_size(), 8);
        assert_sane(&StaticModel::from_file(&file).unwrap(), barrel_path);
    }
}

#[test]
fn a_monster_motion_animates_the_model_skeleton() {
    let Some(assets) = assets() else { return };
    let wolf_path = assets.mob_model_path(102).unwrap();
    let directory = &wolf_path[..wolf_path.rfind('/').unwrap()];
    let skeleton = Skeleton::all_from_file(&GrannyFile::parse(&assets.packs().read(&wolf_path).unwrap()).unwrap()).unwrap().remove(0);
    assert!(skeleton.bones.len() > 10 && skeleton.bones[0].parent_index.is_none());
    // `00.gr2` .. are the motions the `.msa` files of the same folder name (00 = wait).
    let motion_path = format!("{directory}/00_1.gr2");
    let animations = Animation::all_from_bytes(&assets.packs().read(&motion_path).unwrap()).unwrap();
    assert_eq!(animations.len(), 1, "{motion_path}");
    let animation = &animations[0];
    assert!(animation.duration > 0.1 && animation.duration < 30.0, "{}", animation.duration);
    assert_eq!(animation.unreadable_curve_count, 0);
    // Most skeleton bones have a track.
    let tracked = skeleton.bones.iter().filter(|bone| animation.track(&bone.name).is_some()).count();
    assert!(tracked * 10 >= skeleton.bones.len() * 8, "{tracked} of {}", skeleton.bones.len());

    let rest = skeleton.world_transforms(&skeleton.rest_local_transforms());
    let mut moved = false;
    for step in 0..=8 {
        let time = animation.duration * step as f32 / 8.0;
        let locals = animation.sample_skeleton(&skeleton, time);
        assert_eq!(locals.len(), skeleton.bones.len());
        for local in &locals {
            let length: f32 = local.orientation.iter().map(|value| value * value).sum();
            assert!((length - 1.0).abs() < 1e-3 && local.position.iter().all(|value| value.is_finite()));
        }
        let world = skeleton.world_transforms(&locals);
        // The pose stays near the model (units are centimetres) and differs from the bind pose somewhere.
        assert!(world.iter().all(|transform| transform.translation.iter().all(|value| value.abs() < 1000.0)));
        moved |= world.iter().zip(&rest).any(|(posed, bind)| (0..3).any(|axis| (posed.translation[axis] - bind.translation[axis]).abs() > 0.5));
    }
    assert!(moved, "the wait motion does not move any bone");
}

#[test]
fn a_sample_of_all_granny_files_is_readable() {
    let Some(assets) = assets() else { return };
    // Every 40th .gr2 file of all packs (the full scan is `cargo run --release --example granny_scan`).
    let mut paths: Vec<String> = assets.packs().archives().into_iter().filter_map(|(_, archive)| archive.ok()).flat_map(|archive| archive.entries().iter().map(|entry| entry.filename.clone())).filter(|name| name.ends_with(".gr2")).collect();
    paths.sort();
    paths.dedup();
    let sample: Vec<&String> = paths.iter().step_by(40).collect();
    let mut failures = Vec::new();
    let mut animation_count = 0;
    for path in &sample {
        let result = assets.packs().read(path).map_err(|error| error.to_string()).and_then(|bytes| GrannyFile::parse(&bytes).map_err(|error| error.to_string()));
        match result {
            Ok(file) => {
                for animation in Animation::all_from_file(&file).unwrap() {
                    assert_eq!(animation.unreadable_curve_count, 0, "{path}");
                    animation_count += 1;
                }
            }
            // Known broken data: line ending converted files (property/n/obj/snow.m) and one zero filled file.
            Err(error) => failures.push(format!("{path}: {error}")),
        }
    }
    eprintln!("{} of {} sampled .gr2 files read, {animation_count} animations; unreadable: {:?}", sample.len() - failures.len(), sample.len(), &failures[..failures.len().min(5)]);
    assert!(sample.len() > 300 && animation_count > 100);
    assert!(failures.len() * 50 <= sample.len(), "{} of {} fail: {:?}", failures.len(), sample.len(), &failures[..failures.len().min(8)]);
}
