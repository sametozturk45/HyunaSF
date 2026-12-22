//! Unit tests of `src/shared/assets/src/formats/granny/animation.rs`; compiled into that module as its `tests` child.

use super::*;
use crate::formats::granny::model::Bone;
use crate::formats::test_packs::packs;

fn linear_curve(degree: u8) -> Curve {
    Curve { format: CurveFormat::DaK32fC32f, degree, dimension: 3, knots: vec![0.0, 1.0, 3.0], controls: vec![0.0, 0.0, 0.0, 10.0, 20.0, 30.0, 30.0, 20.0, 10.0] }
}

#[test]
fn curves_interpolate_between_knots_and_clamp_outside() {
    let curve = linear_curve(1);
    assert_eq!(curve.sample(-1.0, false).unwrap(), vec![0.0, 0.0, 0.0]);
    assert_eq!(curve.sample(0.5, false).unwrap(), vec![5.0, 10.0, 15.0]);
    assert_eq!(curve.sample(2.0, false).unwrap(), vec![20.0, 20.0, 20.0]);
    assert_eq!(curve.sample(9.0, false).unwrap(), vec![30.0, 20.0, 10.0]);
    // Degree 0 holds the value of the last knot not after the time.
    assert_eq!(linear_curve(0).sample(2.9, false).unwrap(), vec![10.0, 20.0, 30.0]);
    assert!(Curve::identity(CurveFormat::DaIdentity, 3).sample(1.0, false).is_none());
    assert_eq!(Curve::constant(CurveFormat::D3Constant32f, vec![1.0, 2.0, 3.0]).sample(5.0, false).unwrap(), vec![1.0, 2.0, 3.0]);
    assert!(linear_curve(1).is_animated() && !Curve::constant(CurveFormat::D3Constant32f, vec![1.0; 3]).is_animated());
}

#[test]
fn quaternions_blend_along_the_short_arc() {
    let half = std::f32::consts::FRAC_1_SQRT_2;
    // Identity to a quarter turn around Z: half way is an eighth turn.
    let middle = blend_quaternions(&[0.0, 0.0, 0.0, 1.0], &[0.0, 0.0, half, half], 0.5);
    let eighth = (std::f32::consts::PI / 8.0).sin();
    assert!((middle[2] - eighth).abs() < 1e-3, "{middle:?}");
    // The same rotation with the opposite sign blends without a detour.
    let flipped = blend_quaternions(&[0.0, 0.0, 0.0, 1.0], &[0.0, 0.0, -half, -half], 0.5);
    assert!((flipped[2] - eighth).abs() < 1e-3 && flipped[3] > 0.9, "{flipped:?}");
}

#[test]
fn packed_quaternions_unpack_to_unit_length() {
    // Selector 0x7777 picks offset 0 and scale 0.1767767 for every component: a stored value v means
    // v * 0.1767767 / 32767. A word of 0 stores 0.
    let (scales, offsets) = quaternion_tables(0x7777, FIFTEEN_BIT_STEP);
    assert!(offsets.iter().all(|offset| *offset == 0.0));
    // Rebuilt component 3 (w): flags 1 and 1 in the second and third words; x = y = 0, z = 0.1767767 * 1.
    let quaternion = unpack_quaternion([0, 0x8000, 0x8000 | 32767], 15, &scales, &offsets);
    assert_eq!(quaternion[0], 0.0);
    assert!((quaternion[2] - 0.176_776_69).abs() < 1e-5, "{quaternion:?}");
    let length: f32 = quaternion.iter().map(|value| value * value).sum();
    assert!((length - 1.0).abs() < 1e-5 && quaternion[3] > 0.0);
    // The sign flag of the first word negates the rebuilt component.
    assert!(unpack_quaternion([0x8000, 0x8000, 0x8000], 15, &scales, &offsets)[3] < 0.0);
    // Without flags the rebuilt component is x; the stored ones are y, z, w.
    let rebuilt_x = unpack_quaternion([0, 0, 0], 15, &scales, &offsets);
    assert_eq!(rebuilt_x, [1.0, 0.0, 0.0, 0.0]);
    // The 8 bit variant uses bit 7 as the flag.
    let (small_scales, small_offsets) = quaternion_tables(0x7777, SEVEN_BIT_STEP);
    assert!(unpack_quaternion([0x80, 0, 0], 7, &small_scales, &small_offsets)[0] < 0.0);
}

#[test]
fn quantized_controls_expand_to_the_full_dimension() {
    let (dimension, values) = scaled_controls(&[2.0], &[0.5], &[1.0], ComponentLayout::UniformDiagonal).unwrap();
    assert_eq!((dimension, values), (9, vec![2.0, 0.0, 0.0, 0.0, 2.0, 0.0, 0.0, 0.0, 2.0]));
    let (dimension, values) = scaled_controls(&[1.0, 2.0, 3.0], &[1.0, 2.0, 3.0], &[0.0, 0.0, 1.0], ComponentLayout::Diagonal).unwrap();
    assert_eq!((dimension, values[8]), (9, 10.0));
    let (dimension, values) = scaled_controls(&[4.0], &[1.0, 0.0, -1.0], &[0.0, 5.0, 0.0], ComponentLayout::SameForAllThree).unwrap();
    assert_eq!((dimension, values), (3, vec![4.0, 5.0, -4.0]));
    let (knots, controls) = split_knots_controls(&[0.0, 30.0, 7.0, 8.0], 1, 30.0).unwrap();
    assert_eq!((knots, controls), (vec![0.0, 1.0], vec![7.0, 8.0]));
    assert!(split_knots_controls(&[0.0, 30.0, 7.0], 1, 30.0).is_none());
    // OneOverKnotScaleTrunc 0x41F0 is the float 30.0.
    assert_eq!(truncated_float(0x41F0), 30.0);
    assert_eq!(CurveFormat::from_header_member_name("CurveDataHeader_D4nK16uC15u"), Some(CurveFormat::D4nK16uC15u));
    assert_eq!(CurveFormat::from_header_member_name("Degree"), None);
}

/// A rest pose that differs from identity in every part.
fn distinct_rest() -> BoneTransform {
    let half = std::f32::consts::FRAC_1_SQRT_2;
    BoneTransform { position: [1.0, 2.0, 3.0], orientation: [0.0, 0.0, half, half], scale_shear: [[2.0, 0.0, 0.0], [0.0, 2.0, 0.0], [0.0, 0.0, 2.0]] }
}

#[test]
fn an_identity_curve_means_identity_and_an_unreadable_one_the_rest_pose() {
    let rest = distinct_rest();
    let track_of = |curve: &dyn Fn(usize) -> Curve| TransformTrack { name: "Bip01".into(), position: curve(3), orientation: curve(4), scale_shear: curve(9) };
    // Granny 2.4 files say identity with an empty `granny_curve`, newer ones with `DaIdentity`.
    for format in [CurveFormat::DaIdentity, CurveFormat::Legacy] {
        assert!(Curve::identity(format, 3).is_identity());
        assert_eq!(track_of(&|dimension| Curve::identity(format, dimension)).sample(0.3, &rest), BoneTransform::IDENTITY, "{format:?}");
    }
    assert!(!Curve::unreadable(3).is_identity());
    assert_eq!(track_of(&Curve::unreadable).sample(0.3, &rest), rest);
    let not_finite = track_of(&|dimension| Curve::constant(CurveFormat::DaConstant32f, vec![f32::NAN; dimension]));
    assert_eq!(not_finite.sample(0.3, &rest), rest);
}

/// The rider's wait stores the position of `Bip01` as identity. Armour bodies have the bone at zero anyway; this
/// costume body rests it 93 cm up, and a rider in it stood in the air above the saddle.
#[test]
fn a_rider_in_a_costume_body_sits_in_the_saddle_while_waiting() {
    let Some(packs) = packs() else { return };
    let body = packs.read("d:/ymir work/pc/plechito/halloween2022_1/assassin_w.gr2").unwrap();
    let skeleton = Skeleton::all_from_file(&GrannyFile::parse(&body).unwrap()).unwrap().into_iter().find(|skeleton| skeleton.bones.iter().any(|bone| bone.name == "Bip01 Pelvis")).expect("the body's skeleton");
    let index_of = |name: &str| skeleton.bones.iter().position(|bone| bone.name == name).unwrap();
    assert!(skeleton.bones[index_of("Bip01")].rest_transform.position[2] > 90.0, "the body no longer shows the case");
    for motion in ["wait", "wait_1", "wait_2", "run", "damage"] {
        let animation = Animation::all_from_bytes(&packs.read(&format!("d:/ymir work/pc/assassin/horse/{motion}.gr2")).unwrap()).unwrap().remove(0);
        let world = skeleton.world_transforms(&animation.sample_skeleton(&skeleton, 0.0));
        let height = world[index_of("Bip01 Pelvis")].translation[2];
        assert!(height.abs() < 10.0, "{motion}: the pelvis is {height} cm above the saddle");
    }
}

#[test]
fn bones_without_a_track_or_a_usable_value_keep_the_rest_pose() {
    let rest = BoneTransform { position: [1.0, 2.0, 3.0], ..BoneTransform::IDENTITY };
    let track = TransformTrack {
        name: "Bip01".into(),
        position: Curve::identity(CurveFormat::DaIdentity, 3),
        orientation: Curve::constant(CurveFormat::D4Constant32f, vec![0.0, 0.0, 0.0, 2.0]),
        scale_shear: Curve::identity(CurveFormat::DaIdentity, 9),
    };
    let sample = track.sample(0.3, &rest);
    // The track is there and says identity: zero, not the rest position (Granny's meaning of a curve without knots).
    assert_eq!(sample.position, [0.0, 0.0, 0.0]);
    let broken = TransformTrack { position: Curve::constant(CurveFormat::D3Constant32f, vec![f32::NAN; 3]), ..track.clone() };
    assert_eq!(broken.sample(0.0, &rest).position, rest.position);
    assert_eq!(sample.orientation, [0.0, 0.0, 0.0, 1.0]);
    assert_eq!(sample.scale_shear, BoneTransform::IDENTITY.scale_shear);

    let skeleton = Skeleton {
        name: "test".into(),
        bones: vec![Bone::new("Bip01", None, rest), Bone::new("Hand", Some(0), BoneTransform { position: [0.0, 0.0, 1.0], ..BoneTransform::IDENTITY })],
        ..Skeleton::default()
    };
    let mut animation = Animation { name: "wait".into(), duration: 2.0, track_groups: vec![TrackGroup { name: "g".into(), transform_tracks: vec![track], ..TrackGroup::default() }], ..Animation::default() };
    animation.track_groups[0].transform_tracks[0].position = Curve { format: CurveFormat::DaK32fC32f, degree: 1, dimension: 3, knots: vec![0.0, 2.0], controls: vec![0.0, 0.0, 0.0, 0.0, 0.0, 10.0] };
    let locals = animation.sample_skeleton(&skeleton, 1.0);
    assert_eq!(locals[0].position, [0.0, 0.0, 5.0]);
    assert_eq!(locals[1], skeleton.bones[1].rest_transform);
    let world = skeleton.world_transforms(&locals);
    assert_eq!(world[1].translation, [0.0, 0.0, 6.0]);
    assert_eq!(animation.looped_time(5.0), 1.0);
}

#[test]
fn an_animation_carries_its_model_as_fast_as_its_longest_way() {
    let group = |loop_translation| TrackGroup { loop_translation, ..TrackGroup::default() };
    let run = Animation { duration: 0.5, track_groups: vec![group([0.0; 3]), group([0.0, -400.0, 300.0])], ..Animation::default() };
    assert_eq!(run.carrying_speed(), 1000.0);
    assert_eq!(Animation { duration: 0.0, ..run.clone() }.carrying_speed(), 0.0);
    assert_eq!(Animation { track_groups: Vec::new(), ..run }.carrying_speed(), 0.0);
}
