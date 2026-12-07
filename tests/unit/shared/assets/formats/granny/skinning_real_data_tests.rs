//! The skinning data of the Granny reader against the character and monster models of the client packs. Every test
//! returns silently when the packs are not in the repository. The full scan prints a report:
//! `cargo test --release -p hyunasf-assets skinning_data_of_every_character_and_monster -- --ignored --nocapture`.

use std::collections::BTreeMap;

use super::animation::Animation;
use super::container::GrannyFile;
use super::model::{AffineTransform, ModelMesh, Skeleton, StaticModel};
use super::skinning::{BoneBindingMap, skinned_bounds};
use crate::client_pack::PackCollection;
use crate::formats::test_packs::{all_paths, packs};

const WARRIOR_BODY: &str = "d:/ymir work/pc/warrior/warrior_novice.gr2";
const WARRIOR_HAIR: &str = "d:/ymir work/pc/warrior/hair/hair_1_4.gr2";
const WARRIOR_WAIT: &str = "d:/ymir work/pc/warrior/general/wait.gr2";
const WARRIOR_RUN: &str = "d:/ymir work/pc/warrior/general/run.gr2";
/// A monster that carries its weapon as a rigid mesh bound to a bone of its own.
const MONSTER_WITH_RIGID_WEAPON: &str = "d:/ymir work/monster/barbarian_bow/barbarian_bow.gr2";

fn model(packs: &PackCollection, path: &str) -> StaticModel {
    StaticModel::parse(&packs.read(path).unwrap_or_else(|error| panic!("{path}: {error}"))).unwrap_or_else(|error| panic!("{path}: {error}"))
}

fn animation(packs: &PackCollection, path: &str) -> Animation {
    Animation::all_from_bytes(&packs.read(path).unwrap_or_else(|error| panic!("{path}: {error}"))).unwrap_or_else(|error| panic!("{path}: {error}")).remove(0)
}

/// How far `transform` is from doing nothing, measured on points about a character's size away from the origin.
fn distance_from_identity(transform: &AffineTransform) -> f32 {
    const PROBE: f32 = 100.0;
    [[PROBE, 0.0, 0.0], [0.0, PROBE, 0.0], [0.0, 0.0, PROBE], [0.0; 3]].iter().flat_map(|point| transform.apply_to_point(*point).into_iter().zip(*point).map(|(moved, original)| (moved - original).abs())).fold(0.0, f32::max)
}

/// What is wrong with the skinning data of one mesh, if anything.
fn mesh_inconsistency(mesh: &ModelMesh) -> Option<String> {
    if mesh.bone_indices.len() != mesh.positions.len() || mesh.bone_weights.len() != mesh.positions.len() {
        return Some(format!("{} positions, {} bone indices, {} bone weights", mesh.positions.len(), mesh.bone_indices.len(), mesh.bone_weights.len()));
    }
    for (indices, weights) in mesh.bone_indices.iter().zip(&mesh.bone_weights) {
        if (weights.iter().sum::<f32>() - 1.0).abs() > 1e-3 || weights.iter().any(|weight| !(0.0..=1.0 + 1e-3).contains(weight)) {
            return Some(format!("weights {weights:?}"));
        }
        if indices.iter().zip(weights).any(|(index, weight)| *weight > 0.0 && usize::from(*index) >= mesh.bone_bindings.len().max(1)) {
            return Some(format!("bone index outside the {} bindings: {indices:?}", mesh.bone_bindings.len()));
        }
    }
    None
}

/// Height of the box around every mesh of `model` in the pose `skinning` (one transform per skeleton bone).
fn posed_bounds(model: &StaticModel, skeleton: &Skeleton, skinning: &[AffineTransform]) -> ([f32; 3], [f32; 3]) {
    let boxes: Vec<([f32; 3], [f32; 3])> = model.meshes.iter().filter_map(|mesh| skinned_bounds(mesh, &BoneBindingMap::resolve(&mesh.bone_bindings, skeleton).mesh_transforms(skinning))).collect();
    boxes.iter().skip(1).fold(boxes[0], |(minimum, maximum), (low, high)| (std::array::from_fn(|axis| minimum[axis].min(low[axis])), std::array::from_fn(|axis| maximum[axis].max(high[axis]))))
}

#[test]
fn the_warrior_is_bound_to_its_skeleton_and_moves_with_its_animations() {
    let Some(packs) = packs() else { return };
    let body = model(&packs, WARRIOR_BODY);
    let skeleton = &body.skeletons[0];
    assert!(body.meshes.iter().all(|mesh| mesh.skinned && mesh.skeleton_index == Some(0) && mesh.bone_bindings.len() > 50), "every mesh of the body is skinned");
    for mesh in &body.meshes {
        assert_eq!(mesh_inconsistency(mesh), None, "{}", mesh.name);
        assert!(BoneBindingMap::resolve(&mesh.bone_bindings, skeleton).unresolved_bone_names.is_empty());
    }

    // The exporter moved the model to the origin: the root's rest transform is empty, the placement has the hip
    // height, and with it the bind pose leaves every vertex where it is stored.
    assert!(skeleton.initial_placement.position[2] > 50.0, "{:?}", skeleton.initial_placement);
    let bind_skinning = skeleton.skinning_transforms(&skeleton.bind_world_transforms());
    let worst = bind_skinning.iter().map(distance_from_identity).fold(0.0, f32::max);
    assert!(worst < 0.05, "bind pose moves vertices by {worst}");
    let (bind_minimum, bind_maximum) = posed_bounds(&body, skeleton, &bind_skinning);
    let bind_height = bind_maximum[2] - bind_minimum[2];
    assert!((150.0..220.0).contains(&bind_height), "bind pose height {bind_height}");

    // Hair is a model of its own, bound to the body's bones by name.
    let hair = model(&packs, WARRIOR_HAIR);
    assert!(hair.meshes.iter().all(|mesh| { mesh.skinned && BoneBindingMap::resolve(&mesh.bone_bindings, skeleton).unresolved_bone_names.is_empty() }));

    // Animated: the model keeps its size, stands on the ground, and the pose changes over time.
    for path in [WARRIOR_WAIT, WARRIOR_RUN] {
        let animation = animation(&packs, path);
        assert!(animation.duration > 0.2, "{path}: {} s", animation.duration);
        let pose_at = |time: f32| skeleton.skinning_transforms(&skeleton.world_transforms(&animation.sample_skeleton(skeleton, time)));
        let (start, middle) = (pose_at(0.0), pose_at(animation.duration * 0.5));
        for pose in [&start, &middle] {
            let (minimum, maximum) = posed_bounds(&body, skeleton, pose);
            let height = maximum[2] - minimum[2];
            assert!((bind_height * 0.6..bind_height * 1.2).contains(&height), "{path}: height {height}, bind pose {bind_height}");
            assert!(minimum[2].abs() < 25.0, "{path}: lowest point {}", minimum[2]);
        }
        let difference = start.iter().zip(&middle).map(|(first, second)| first.translation.iter().zip(second.translation).map(|(a, b)| (a - b).abs()).fold(0.0, f32::max)).fold(0.0, f32::max);
        assert!(difference > 0.5, "{path}: the pose does not change ({difference})");
    }
}

#[test]
fn a_rigid_weapon_mesh_is_stored_in_model_space_and_follows_its_bone() {
    let Some(packs) = packs() else { return };
    let monster = model(&packs, MONSTER_WITH_RIGID_WEAPON);
    let skeleton = &monster.skeletons[0];
    let weapon = monster.meshes.iter().find(|mesh| !mesh.skinned).expect("a rigid mesh");
    assert_eq!(weapon.bone_bindings.len(), 1);
    assert!(weapon.bone_indices.iter().all(|indices| *indices == [0; 4]) && weapon.bone_weights.iter().all(|weights| *weights == [1.0, 0.0, 0.0, 0.0]));
    // The vertices are around the bone's place in the bind pose (not around the origin, as bone space would be).
    let bone_index = skeleton.bone_index(&weapon.bone_bindings[0].bone_name).expect("the weapon's bone");
    let bone_position = skeleton.bind_world_transforms()[bone_index].translation;
    let (minimum, maximum) = skinned_bounds(weapon, &[AffineTransform::IDENTITY]).unwrap();
    assert!((0..3).all(|axis| (minimum[axis] - 1.0..=maximum[axis] + 1.0).contains(&bone_position[axis])), "bone at {bone_position:?}, mesh {minimum:?} .. {maximum:?}");
    // And the bind pose leaves it there.
    let bind_skinning = skeleton.skinning_transforms(&skeleton.bind_world_transforms());
    assert!(distance_from_identity(&bind_skinning[bone_index]) < 0.05);
}

/// Totals of the full scan.
#[derive(Debug, Default)]
struct ScanReport {
    files: usize,
    unreadable_files: usize,
    files_without_meshes: usize,
    files_with_several_skeletons: usize,
    skinned_meshes: usize,
    rigid_meshes: usize,
    meshes_without_skeleton: usize,
    meshes_without_bindings: usize,
    most_bindings: usize,
    /// Bindings naming a bone their own skeleton does not have.
    unresolved_bindings: usize,
    /// Skeletons whose placed rest pose is not the pose the inverse bind matrices describe.
    skeletons_with_moving_bind_pose: usize,
    skeletons: usize,
    inconsistencies: Vec<String>,
    examples: BTreeMap<&'static str, Vec<String>>,
}

impl ScanReport {
    fn example(&mut self, kind: &'static str, text: String) {
        let examples = self.examples.entry(kind).or_default();
        if examples.len() < 5 {
            examples.push(text);
        }
    }
}

#[test]
#[ignore = "reads every character and monster model in the packs; run with --release"]
fn skinning_data_of_every_character_and_monster_is_consistent() {
    let Some(packs) = packs() else { return };
    let paths = all_paths(&packs);
    let mut report = ScanReport::default();
    for path in paths.iter().filter(|path| path.ends_with(".gr2") && ["d:/ymir work/pc/", "d:/ymir work/pc2/", "d:/ymir work/pc3/", "d:/ymir work/monster/", "d:/ymir work/monster2/", "d:/ymir work/npc/", "d:/ymir work/npc2/"].iter().any(|prefix| path.starts_with(prefix))) {
        report.files += 1;
        let Some(model) = packs.read(path).ok().and_then(|bytes| GrannyFile::parse(&bytes).ok()).and_then(|file| StaticModel::from_file(&file).ok()) else {
            report.unreadable_files += 1;
            continue;
        };
        if model.meshes.is_empty() {
            report.files_without_meshes += 1;
            continue;
        }
        if model.skeletons.len() > 1 {
            report.files_with_several_skeletons += 1;
            report.example("several skeletons", format!("{path}: {}", model.skeletons.len()));
        }
        for skeleton in &model.skeletons {
            report.skeletons += 1;
            let worst = skeleton.skinning_transforms(&skeleton.bind_world_transforms()).iter().map(distance_from_identity).fold(0.0, f32::max);
            if worst.is_nan() || worst > 0.5 {
                report.skeletons_with_moving_bind_pose += 1;
                report.example("bind pose moves vertices", format!("{path}: {} by {worst}", skeleton.name));
            }
        }
        for mesh in &model.meshes {
            if mesh.skinned {
                report.skinned_meshes += 1
            } else {
                report.rigid_meshes += 1
            }
            report.most_bindings = report.most_bindings.max(mesh.bone_bindings.len());
            if mesh.bone_bindings.is_empty() {
                report.meshes_without_bindings += 1;
                report.example("no bindings", format!("{path}: {}", mesh.name));
            }
            if let Some(problem) = mesh_inconsistency(mesh) {
                report.inconsistencies.push(format!("{path}: {}: {problem}", mesh.name));
            }
            match mesh.skeleton_index.and_then(|index| model.skeletons.get(index)) {
                Some(skeleton) => {
                    let unresolved = BoneBindingMap::resolve(&mesh.bone_bindings, skeleton).unresolved_bone_names;
                    if !unresolved.is_empty() {
                        report.unresolved_bindings += unresolved.len();
                        report.example("unresolved bindings", format!("{path}: {}: {unresolved:?}", mesh.name));
                    }
                }
                None => {
                    report.meshes_without_skeleton += 1;
                    report.example("no skeleton", format!("{path}: {}", mesh.name));
                }
            }
        }
    }
    println!("{report:#?}");
    assert!(report.files > 5_000, "{} files", report.files);
    assert!(report.inconsistencies.is_empty(), "{:#?}", report.inconsistencies);
    assert!(report.most_bindings <= usize::from(u8::MAX) + 1, "a mesh has {} bindings, more than a byte index reaches", report.most_bindings);
    assert_eq!(report.unresolved_bindings, 0);
    // A few files carry meshes no model binds (28 when this was written; the client never draws those), and four
    // skeletons were re-posed after their meshes were bound.
    assert!(report.meshes_without_skeleton * 100 <= report.skinned_meshes + report.rigid_meshes, "{} meshes belong to no model", report.meshes_without_skeleton);
    assert!(report.skeletons_with_moving_bind_pose * 100 <= report.skeletons, "{} skeletons are not bound in their placed rest pose", report.skeletons_with_moving_bind_pose);
}
