//! Unit tests of `src/shared/assets/src/formats/granny/skinning.rs`; compiled into that module as its `tests` child.

use super::*;
use crate::formats::granny::model::{Bone, normalized_bone_weights, sanitized_bone_influences};

const HALF: f32 = std::f32::consts::FRAC_1_SQRT_2;

fn assert_close(actual: [f32; 3], expected: [f32; 3]) {
    assert!(actual.iter().zip(expected).all(|(actual, expected)| (actual - expected).abs() < 1e-4), "{actual:?}, expected {expected:?}");
}

/// An arm along +X: a shoulder at the origin and an elbow ten units out, exported from a scene where the whole
/// model stood five units up.
fn arm() -> Skeleton {
    let skeleton = Skeleton {
        name: "arm".into(),
        bones: vec![Bone::new("Shoulder", None, BoneTransform::IDENTITY), Bone::new("Elbow", Some(0), BoneTransform { position: [10.0, 0.0, 0.0], ..BoneTransform::IDENTITY })],
        initial_placement: BoneTransform { position: [0.0, 0.0, 5.0], ..BoneTransform::IDENTITY },
    };
    skeleton.with_inverse_bind_from_rest()
}

#[test]
fn transforms_invert_and_convert_between_matrix_layouts() {
    let transform = AffineTransform::from_parts([1.0, 2.0, 3.0], [0.0, 0.0, HALF, HALF], [[2.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 0.5]]);
    let inverse = transform.inverse().unwrap();
    assert_close(inverse.apply_to_point(transform.apply_to_point([4.0, -5.0, 6.0])), [4.0, -5.0, 6.0]);
    assert_close(transform.after(&inverse).apply_to_point([7.0, 8.0, 9.0]), [7.0, 8.0, 9.0]);
    assert!(AffineTransform { linear: [[0.0; 3]; 3], translation: [0.0; 3] }.inverse().is_none());

    // Column major: the fourth column is the translation, and a column is where a unit axis ends up.
    let matrix = transform.to_column_major_matrix();
    assert_eq!(matrix[3], [1.0, 2.0, 3.0, 1.0]);
    assert_close([matrix[0][0], matrix[0][1], matrix[0][2]], transform.apply_to_vector([1.0, 0.0, 0.0]));
    // Granny's row vector layout is the same sixteen numbers: rows there are columns here.
    let stored: [f32; 16] = std::array::from_fn(|index| matrix[index / 4][index % 4]);
    assert_eq!(AffineTransform::from_row_vector_matrix(&stored), transform);
}

#[test]
fn the_bind_pose_leaves_vertices_where_they_are_stored() {
    let skeleton = arm();
    let bind_world = skeleton.bind_world_transforms();
    assert_close(bind_world[1].translation, [10.0, 0.0, 5.0]);
    for transform in skeleton.skinning_transforms(&bind_world) {
        assert_close(transform.apply_to_point([3.0, 4.0, 5.0]), [3.0, 4.0, 5.0]);
    }
    // The rest pose alone lacks the placement: everything is five units lower, as the client shows a model
    // nothing animates.
    let rest_world = skeleton.world_transforms(&skeleton.rest_local_transforms());
    assert_close(skeleton.skinning_transforms(&rest_world)[1].apply_to_point([3.0, 4.0, 5.0]), [3.0, 4.0, 0.0]);
    // Bones the pose does not cover stay unmoved.
    assert_eq!(skeleton.skinning_transforms(&bind_world[..1])[1], AffineTransform::IDENTITY);
}

#[test]
fn bending_a_bone_moves_its_vertices_around_the_joint() {
    let skeleton = arm();
    // The elbow turns a quarter around Z; the animation also places the root where the scene had it.
    let locals = vec![skeleton.initial_placement, BoneTransform { orientation: [0.0, 0.0, HALF, HALF], ..skeleton.bones[1].rest_transform }];
    let skinning = skeleton.skinning_transforms(&skeleton.world_transforms(&locals));
    // A vertex of the forearm, four units past the elbow: it now points along +Y from the elbow.
    let forearm_vertex = [14.0, 0.0, 5.0];
    assert_close(skinned_position(forearm_vertex, [1, 0, 0, 0], [1.0, 0.0, 0.0, 0.0], &skinning), [10.0, 4.0, 5.0]);
    // The upper arm does not move, and a vertex shared half and half ends up in between.
    assert_close(skinned_position(forearm_vertex, [0, 0, 0, 0], [1.0, 0.0, 0.0, 0.0], &skinning), forearm_vertex);
    assert_close(skinned_position(forearm_vertex, [0, 1, 0, 0], [0.5, 0.5, 0.0, 0.0], &skinning), [12.0, 2.0, 5.0]);
    // A bone index outside the palette leaves the vertex alone.
    assert_close(skinned_position(forearm_vertex, [9, 0, 0, 0], [1.0, 0.0, 0.0, 0.0], &skinning), forearm_vertex);
}

#[test]
fn an_attached_model_follows_the_bone_it_hangs_on() {
    // A sword modelled with its grip two units above its own origin (the exporter moved it there).
    let sword = Skeleton { name: "sword".into(), bones: vec![Bone::new("sword", None, BoneTransform::IDENTITY)], initial_placement: BoneTransform { position: [0.0, 0.0, 2.0], ..BoneTransform::IDENTITY } }.with_inverse_bind_from_rest();
    // The hand it is attached to, somewhere in the character's model space, turned a quarter around Z.
    let hand_world = AffineTransform::from_parts([50.0, 0.0, 100.0], [0.0, 0.0, HALF, HALF], AffineTransform::IDENTITY.linear);
    let skinning = sword.skinning_transforms(&sword.world_transforms_from(&hand_world, &[]));
    // The grip lands in the hand, and the tip (one unit along the sword's +X) follows the hand's turn.
    assert_close(skinning[0].apply_to_point([0.0, 0.0, 2.0]), [50.0, 0.0, 100.0]);
    assert_close(skinning[0].apply_to_point([1.0, 0.0, 2.0]), [50.0, 1.0, 100.0]);
}

#[test]
fn bindings_are_resolved_by_name_and_missing_bones_follow_the_root() {
    let skeleton = arm();
    let binding = |name: &str| BoneBinding { bone_name: name.into(), ..BoneBinding::default() };
    let map = BoneBindingMap::resolve(&[binding("ELBOW"), binding("Tail"), binding("Shoulder")], &skeleton);
    assert_eq!(map.skeleton_bone_indices, vec![1, BoneBindingMap::FALLBACK_BONE_INDEX, 0]);
    assert_eq!(map.unresolved_bone_names, vec!["Tail".to_string()]);

    let moved = |x: f32| AffineTransform { translation: [x, 0.0, 0.0], ..AffineTransform::IDENTITY };
    let palette = map.palette(&[moved(1.0), moved(2.0)]);
    assert_eq!(palette.iter().map(|matrix| matrix[3][0]).collect::<Vec<_>>(), vec![2.0, 1.0, 1.0]);
    assert_eq!(map.mesh_transforms(&[moved(1.0), moved(2.0)])[0], moved(2.0));
    // A mesh without bindings still gets one matrix, and missing skeleton matrices are the identity.
    assert_eq!(BoneBindingMap::default().palette(&[moved(3.0)]), vec![moved(3.0).to_column_major_matrix()]);
    assert_eq!(map.palette(&[]), vec![AffineTransform::IDENTITY.to_column_major_matrix(); 3]);
    let mut reused = vec![[[9.0; 4]; 4]; 7];
    map.write_palette(&[moved(1.0), moved(2.0)], &mut reused);
    assert_eq!(reused, palette);
}

#[test]
fn bone_weights_are_normalized_and_bad_indices_dropped() {
    assert_eq!(normalized_bone_weights([0.5, 0.25, 0.25, 0.0]), [0.5, 0.25, 0.25, 0.0]);
    // Bytes that add up to 254 of 255.
    let normalized = normalized_bone_weights([127.0 / 255.0, 127.0 / 255.0, 0.0, 0.0]);
    assert_eq!(normalized, [0.5, 0.5, 0.0, 0.0]);
    assert_eq!(normalized_bone_weights([0.0; 4]), [1.0, 0.0, 0.0, 0.0]);
    assert_eq!(normalized_bone_weights([f32::NAN, 1.0, 0.0, 0.0]), [1.0, 0.0, 0.0, 0.0]);
    assert_eq!(normalized_bone_weights([-1.0, 1.0, 0.0, 0.0]), [1.0, 0.0, 0.0, 0.0]);

    // The second bone does not exist in a mesh with two bindings: its weight goes to the others.
    let (indices, weights) = sanitized_bone_influences([1, 7, 0, 0], [0.25, 0.5, 0.25, 0.0], 2);
    assert_eq!((indices, weights), ([1, 0, 0, 0], [0.5, 0.0, 0.5, 0.0]));
    // No usable bone at all: the vertex follows the first binding.
    assert_eq!(sanitized_bone_influences([300, 300, 300, 300], [0.25; 4], 2), ([0; 4], [1.0, 0.0, 0.0, 0.0]));
    // A mesh without bindings still has the one fallback matrix that index 0 means.
    assert_eq!(sanitized_bone_influences([0, 1, 0, 0], [0.5, 0.5, 0.0, 0.0], 0), ([0; 4], [1.0, 0.0, 0.0, 0.0]));
}

#[test]
fn poses_blend_between_two_samples() {
    let start = [BoneTransform::IDENTITY, BoneTransform { position: [1.0, 0.0, 0.0], ..BoneTransform::IDENTITY }];
    let end = [BoneTransform { position: [0.0, 4.0, 0.0], orientation: [0.0, 0.0, HALF, HALF], scale_shear: [[3.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]] }];
    let middle = blended_local_transforms(&start, &end, 0.5);
    assert_eq!(middle.len(), 2);
    assert_close(middle[0].position, [0.0, 2.0, 0.0]);
    assert_eq!(middle[0].scale_shear[0][0], 2.0);
    // Half of a quarter turn around Z.
    assert!((middle[0].orientation[2] - (std::f32::consts::PI / 8.0).sin()).abs() < 1e-3, "{:?}", middle[0].orientation);
    // The bone only one pose has keeps its transform; the ends are the inputs; nonsense fractions are clamped.
    assert_eq!(middle[1], start[1]);
    assert_eq!(blended_local_transforms(&start, &end, 0.0)[0], start[0]);
    assert_close(blended_local_transforms(&start, &end, 7.0)[0].position, end[0].position);
    assert_eq!(blended_local_transforms(&start, &end, f32::NAN)[0], start[0]);
}

#[test]
fn bounds_follow_the_pose() {
    let mesh = ModelMesh { positions: vec![[0.0, 0.0, 0.0], [1.0, 0.0, 0.0]], bone_indices: vec![[0; 4], [1, 0, 0, 0]], bone_weights: vec![[1.0, 0.0, 0.0, 0.0]; 2], ..ModelMesh::default() };
    let lifted = AffineTransform { translation: [0.0, 0.0, 2.0], ..AffineTransform::IDENTITY };
    assert_eq!(skinned_bounds(&mesh, &[AffineTransform::IDENTITY, lifted]), Some(([0.0, 0.0, 0.0], [1.0, 0.0, 2.0])));
    assert_eq!(skinned_bounds(&ModelMesh::default(), &[]), None);
}
