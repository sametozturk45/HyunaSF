//! Unit tests of `src/client/app/src/game/effect_mesh_animation.rs`; compiled into that module as its `tests` child.

use hyunasf_assets::formats::effect::effect_data::EffectData;

use super::*;

fn mesh(repeats: u8, start_frame: u32) -> EffectMesh {
    let script = format!("BoundingSphereRadius 1.0\nBoundingSpherePosition 0.0 0.0 0.0\nGroup Mesh\n{{\nStartTime 1.0\nList TimeEventPosition\n{{\n0.0 \"MOVING_TYPE_DIRECT\" 0.0 0.0 0.0\n1.0 \"MOVING_TYPE_DIRECT\" 0.0 0.0 10.0\n}}\nMeshFileName \"a.mde\"\nMeshAnimationLoopEnable {repeats}\nMeshAnimationLoopCount 0\nMeshAnimationFrameDelay 0.1\nMeshElementCount 1\nGroup MeshElement00\n{{\nBillboardType 0\nBlendingEnable 1\nBlendingSrcType 3\nBlendingDestType 8\nTextureAnimationLoopEnable 1\nTextureAnimationFrameDelay 0.1\nTextureAnimationStartFrame {start_frame}\nColorOperationType 4\nColorFactor 1.0 0.5 0.25 1.0\nList TimeEventAlpha\n{{\n0.0 1.0\n1.0 0.0\n}}\n}}\n}}\n");
    EffectData::parse(script.as_bytes(), "").unwrap().meshes.remove(0)
}

#[test]
fn a_repeating_mesh_goes_through_its_frames_again_and_again() {
    let mesh = mesh(1, 0);
    let frame_at = |seconds: f32| shown_mesh_frame(&mesh, 3, seconds).map(|shown| shown.frame_index);
    assert_eq!([frame_at(0.9), frame_at(1.05), frame_at(1.25), frame_at(1.35)], [None, Some(0), Some(2), Some(0)]);
}

#[test]
fn a_mesh_that_plays_once_is_gone_after_its_last_frame() {
    let mesh = mesh(0, 0);
    assert_eq!(shown_mesh_frame(&mesh, 3, 1.25).map(|shown| shown.frame_index), Some(2));
    assert_eq!(shown_mesh_frame(&mesh, 3, 1.35), None);
    assert_eq!(shown_mesh_frame(&mesh, 0, 1.05), None);
}

#[test]
fn a_mesh_moves_along_its_path_and_fades_by_its_table() {
    let mesh = mesh(1, 0);
    let shown = shown_mesh_frame(&mesh, 3, 1.5).unwrap();
    assert!((shown.position.z - 5.0).abs() < 1e-3);
    let [red, green, blue, opacity] = mesh_color(&mesh.elements[0], 0.5, &shown);
    assert_eq!((red, green, blue), (1.0, 0.5, 0.25));
    assert!((opacity - 0.25).abs() < 1e-3);
}

#[test]
fn a_picture_waits_for_its_mesh_frame() {
    let mesh = mesh(1, 2);
    let picture_at = |seconds: f32| shown_picture(&mesh.elements[0], 2, &shown_mesh_frame(&mesh, 3, seconds).unwrap());
    assert_eq!([picture_at(1.05), picture_at(1.25)], [None, Some(0)]);
}

#[test]
fn a_mesh_is_over_with_its_animation_or_its_pictures() {
    // Three frames and two pictures of a tenth of a second, beginning after one second.
    assert!((mesh_end_seconds(&mesh(0, 0), 3, [2].into_iter()) - 1.3).abs() < 1e-5);
    assert_eq!(mesh_end_seconds(&mesh(1, 0), 3, [2].into_iter()), f32::INFINITY);
    let mut pictures_once = mesh(1, 0);
    pictures_once.elements[0].texture_animation_loop = false;
    assert!((mesh_end_seconds(&pictures_once, 3, [2].into_iter()) - 1.2).abs() < 1e-5);
    // A mesh without frames shows nothing.
    assert_eq!(mesh_end_seconds(&mesh(1, 0), 0, [2].into_iter()), 1.0);
}

#[test]
fn a_mesh_turns_as_its_billboard_type_says() {
    // A camera that looks along +Y and down by 30 degrees; the right of the screen is +X.
    let pose = hyunasf_render::CameraPose { eye: Vec3::ZERO, target: Vec3::new(0.0, 30f32.to_radians().cos(), -0.5), up: Vec3::Z };
    let camera = CameraAxes::of(&pose);
    let mesh = mesh(1, 0);
    let shown = shown_mesh_frame(&mesh, 3, 1.5).unwrap();
    let turned = |billboard_type: u8, direction: Vec3| mesh_turn(billboard_type, &mesh, &shown, &camera) * direction;
    let assert_close = |actual: Vec3, expected: Vec3| assert!(actual.distance(expected) < 1e-3, "{actual} is not {expected}");
    assert_close(turned(0, Vec3::new(1.0, 2.0, 3.0)), Vec3::new(1.0, 2.0, 3.0));
    // Around the vertical: across the screen, upright, and flattened to how far the camera looks down.
    assert_close(turned(2, Vec3::X), Vec3::X);
    assert_close(turned(2, Vec3::Z), Vec3::Z);
    assert_close(turned(2, Vec3::Y), Vec3::Y * 0.5);
    // To the camera: across the screen; its up is tipped by 90 radians.
    assert_close(turned(1, Vec3::X), Vec3::X);
    assert_close(turned(1, Vec3::Y), camera.up * 90f32.cos() - camera.view * 90f32.sin());
    // Along its movement, which goes up; one that stands still stays as it is.
    assert_close(turned(3, Vec3::NEG_Y), Vec3::Z);
    let mut resting = mesh.clone();
    resting.timing.path.clear();
    assert_eq!(mesh_turn(3, &resting, &shown_mesh_frame(&resting, 3, 1.5).unwrap(), &camera), Mat3::IDENTITY);
}
