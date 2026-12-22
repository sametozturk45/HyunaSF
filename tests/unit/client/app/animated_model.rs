//! Unit tests of `src/client/app/src/animated_model.rs`; compiled into that module as its `tests` child.

use hyunasf_assets::formats::granny::animation::{Curve, CurveFormat, TrackGroup, TransformTrack};
use hyunasf_assets::formats::granny::model::Bone;

use super::*;

/// A clip `duration_seconds` long that moves the bone "Root" along +X, one unit per second.
fn sliding_clip(duration_seconds: f32) -> Arc<AnimationClip> {
    let track = TransformTrack {
        name: "Root".into(),
        position: Curve { format: CurveFormat::DaK32fC32f, degree: 1, dimension: 3, knots: vec![0.0, duration_seconds], controls: vec![0.0, 0.0, 0.0, duration_seconds, 0.0, 0.0] },
        orientation: Curve::identity(CurveFormat::DaIdentity, 4),
        scale_shear: Curve::identity(CurveFormat::DaIdentity, 9),
    };
    Arc::new(AnimationClip {
        pack_path: "slide.gr2".into(),
        animation: Animation { name: "slide".into(), duration: duration_seconds, track_groups: vec![TrackGroup { name: "group".into(), transform_tracks: vec![track], ..TrackGroup::default() }], ..Animation::default() },
    })
}

fn two_bone_skeleton() -> Skeleton {
    Skeleton {
        name: "test".into(),
        bones: vec![Bone::new("Root", None, BoneTransform::IDENTITY), Bone::new("Hand", Some(0), BoneTransform { position: [0.0, 0.0, 2.0], ..BoneTransform::IDENTITY })],
        ..Skeleton::default()
    }
    .with_inverse_bind_from_rest()
}

#[test]
fn looping_wraps_and_once_holds_the_last_pose() {
    assert_eq!(playback_time(PlaybackMode::Looping, 2.0, 5.0), 1.0);
    assert_eq!(playback_time(PlaybackMode::Once, 2.0, 5.0), 2.0);
    assert_eq!(playback_time(PlaybackMode::Once, 2.0, 0.5), 0.5);
    // Before the start, and clips without a length, show the start.
    for (duration, elapsed) in [(2.0, -1.0), (0.0, 1.0), (f32::NAN, 1.0), (2.0, f32::NAN), (-3.0, 1.0)] {
        assert_eq!(playback_time(PlaybackMode::Looping, duration, elapsed), 0.0, "{duration} {elapsed}");
        assert_eq!(playback_time(PlaybackMode::Once, duration, elapsed), 0.0, "{duration} {elapsed}");
    }
}

#[test]
fn a_playback_advances_with_its_speed_and_finishes_only_when_played_once() {
    let mut once = AnimationPlayback::new(sliding_clip(2.0), PlaybackMode::Once).with_speed(2.0);
    once.advance(0.5);
    assert_eq!((once.sample_time(), once.is_finished()), (1.0, false));
    once.advance(f32::NAN);
    once.advance(-4.0);
    assert_eq!(once.sample_time(), 1.0);
    once.advance(3.0);
    assert_eq!((once.sample_time(), once.is_finished()), (2.0, true));
    once.seek(0.25);
    assert_eq!((once.sample_time(), once.is_finished()), (0.25, false));

    let mut looping = AnimationPlayback::new(sliding_clip(2.0), PlaybackMode::Looping);
    looping.advance(5.0);
    assert_eq!((looping.sample_time(), looping.is_finished(), looping.mode()), (1.0, false, PlaybackMode::Looping));
    // The sample is the clip's pose at that time: the root one unit along X, the hand at rest.
    let skeleton = two_bone_skeleton();
    let local_transforms = looping.sample(&skeleton);
    assert_eq!(local_transforms[0].position, [1.0, 0.0, 0.0]);
    assert_eq!(local_transforms[1], skeleton.bones[1].rest_transform);
    assert_eq!(AnimationPlayback::new(sliding_clip(2.0), PlaybackMode::Once).with_speed(f32::NAN).speed, 1.0);
}

#[test]
fn poses_carry_world_and_skinning_transforms() {
    let skeleton = two_bone_skeleton();
    // Bind pose: bones where the skeleton has them, vertices unmoved.
    let bind = SkeletonPose::bind(&skeleton);
    assert_eq!(bind.world_transforms()[1].translation, [0.0, 0.0, 2.0]);
    assert!(bind.skinning_transforms().iter().all(|transform| transform.apply_to_point([1.0, 2.0, 3.0]) == [1.0, 2.0, 3.0]));
    // The root moved one unit along X: so did the hand, and so does every vertex.
    let moved = SkeletonPose::from_local_transforms(&skeleton, &[BoneTransform { position: [1.0, 0.0, 0.0], ..BoneTransform::IDENTITY }]);
    assert_eq!(moved.world_transforms()[1].translation, [1.0, 0.0, 2.0]);
    assert_eq!(moved.skinning_transforms()[1].apply_to_point([0.0, 0.0, 2.0]), [1.0, 0.0, 2.0]);
    // Attached to a bone at (5, 0, 0): the part's own root sits on it.
    let attached = SkeletonPose::attached(&skeleton, &AffineTransform { translation: [5.0, 0.0, 0.0], ..AffineTransform::IDENTITY });
    assert_eq!(attached.world_transforms()[0].translation, [5.0, 0.0, 0.0]);
    assert_eq!(attached.skinning_transforms()[1].apply_to_point([0.0, 0.0, 2.0]), [5.0, 0.0, 2.0]);
}

#[test]
fn poses_blend_bone_by_bone() {
    let quarter_turn = [0.0, 0.0, std::f32::consts::FRAC_1_SQRT_2, std::f32::consts::FRAC_1_SQRT_2];
    let from = [BoneTransform::IDENTITY, BoneTransform { position: [9.0, 0.0, 0.0], ..BoneTransform::IDENTITY }];
    let to = [BoneTransform { position: [2.0, 4.0, 0.0], orientation: quarter_turn, ..BoneTransform::IDENTITY }];
    let half = blended_local_transforms(&from, &to, 0.5);
    assert_eq!(half[0].position, [1.0, 2.0, 0.0]);
    // Half of a quarter turn around z, still a unit quaternion.
    let eighth_turn = std::f32::consts::FRAC_PI_8;
    assert!((half[0].orientation[2] - eighth_turn.sin()).abs() < 1e-4 && (half[0].orientation[3] - eighth_turn.cos()).abs() < 1e-4);
    // The bone only one side has is kept; the ends and unusable fractions give the ends.
    assert_eq!(half[1].position, [9.0, 0.0, 0.0]);
    assert_eq!(blended_local_transforms(&from, &to, 0.0)[0], from[0]);
    assert_eq!(blended_local_transforms(&from, &to, 7.0)[0].position, to[0].position);
    assert_eq!(blended_local_transforms(&from, &to, f32::NAN)[0].position, to[0].position);
}

#[test]
fn a_skin_marks_the_surfaces_that_carry_its_source_texture_even_when_it_changes_nothing() {
    let part = |texture_path: Option<&str>| GeometryPart { index_range: 0..3, texture_path: texture_path.map(str::to_string), uses_opacity: false };
    let parts = [part(Some("d:/ymir work/pc/shaman/shaman_cheongnang.dds")), part(Some("d:/ymir work/pc/shaman/shaman_face.dds")), part(None)];
    // The skin of an armor's own model: the texture is "replaced" with itself, spelled the artist's way.
    let own_skin = [SkinReplacement { source: "d:/ymir Work/pc/shaman/shaman_cheongnang.dds".into(), target: "d:/ymir Work/pc/shaman/shaman_cheongnang.dds".into() }];
    assert_eq!(skinned_surfaces(&parts, &own_skin), [true, false, false]);
    assert_eq!(skinned_surfaces(&parts, &[]), [false, false, false]);
}

#[test]
fn clips_report_their_size() {
    // Two knots and six controls of four bytes each; identity curves store nothing.
    assert_eq!(sliding_clip(2.0).memory_bytes(), 8 * 4);
    assert_eq!(sliding_clip(2.0).duration_seconds(), 2.0);
}
