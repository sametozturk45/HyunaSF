//! Unit tests of `src/client/render/src/camera.rs`; compiled into that module as its `tests` child.

use super::*;

fn assert_close(left: Vec3, right: Vec3) {
    assert!((left - right).length() < 1e-3, "{left} != {right}");
}

fn sample_camera() -> Camera {
    let controller = OrbitCameraController::new(Vec3::ZERO, 1000.0);
    Camera { pose: controller.pose(), projection: PerspectiveProjection::game_default(2.0) }
}

#[test]
fn zero_yaw_looks_along_positive_y_with_z_up() {
    let controller = OrbitCameraController::new(Vec3::new(10.0, 20.0, 30.0), 100.0);
    assert_close(controller.pose().eye, Vec3::new(10.0, -80.0, 30.0));
    // In view space the camera looks down -Z, +X is right and +Y is up.
    let view = controller.pose().view_matrix();
    assert_close(view.transform_point3(Vec3::new(10.0, 20.0, 30.0)), Vec3::new(0.0, 0.0, -100.0));
    assert_close(view.transform_vector3(Vec3::X), Vec3::X);
    assert_close(view.transform_vector3(Vec3::Z), Vec3::Y);
}

#[test]
fn yaw_and_pitch_move_the_eye() {
    let mut controller = OrbitCameraController::new(Vec3::ZERO, 10.0);
    controller.rotate(std::f32::consts::FRAC_PI_2, 0.0);
    assert_close(controller.pose().eye, Vec3::new(10.0, 0.0, 0.0));
    controller.rotate(0.0, 10.0);
    assert_eq!(controller.pitch_radians, OrbitCameraController::PITCH_LIMIT_RADIANS);
    assert!(controller.pose().eye.z > 9.9);
    controller.rotate(std::f32::consts::TAU, -20.0);
    assert_eq!(controller.pitch_radians, -OrbitCameraController::PITCH_LIMIT_RADIANS);
    assert!((controller.yaw_radians - std::f32::consts::FRAC_PI_2).abs() < 1e-4);
}

#[test]
fn the_free_camera_looks_and_flies_along_its_heading() {
    let mut camera = FreeCameraController::new(Vec3::ZERO, 0.0, 0.0);
    assert_close(camera.forward(), Vec3::Y);
    assert_close(camera.right(), Vec3::X);
    // A quarter turn to the left looks toward -X; right is then +Y.
    camera.rotate(std::f32::consts::FRAC_PI_2, 0.0);
    assert_close(camera.forward(), Vec3::NEG_X);
    assert_close(camera.right(), Vec3::Y);
    camera.fly(10.0, 2.0, 3.0);
    assert_close(camera.position, Vec3::new(-10.0, 2.0, 3.0));
    // Looking down is limited just short of straight down, and the view stays upright.
    camera.rotate(0.0, -10.0);
    assert_eq!(camera.pitch_radians, -OrbitCameraController::PITCH_LIMIT_RADIANS);
    assert!(camera.forward().z < -0.99);
    let view = FreeCameraController::new(Vec3::ZERO, 0.0, 0.0).pose().view_matrix();
    assert_close(view.transform_vector3(Vec3::X), Vec3::X);
    assert_close(view.transform_vector3(Vec3::Z), Vec3::Y);
}

#[test]
fn zoom_is_clamped() {
    let mut controller = OrbitCameraController::new(Vec3::ZERO, 100.0);
    controller.zoom(1.0);
    assert!((controller.distance - 90.0).abs() < 1e-3);
    controller.zoom(1000.0);
    assert_eq!(controller.distance, controller.minimum_distance);
    controller.zoom(-1000.0);
    assert_eq!(controller.distance, controller.maximum_distance);
}

#[test]
fn pan_moves_the_target_in_the_screen_plane() {
    let mut controller = OrbitCameraController::new(Vec3::ZERO, 100.0);
    controller.pan(0.5, 0.25);
    assert_close(controller.target, Vec3::new(50.0, 0.0, 25.0));
}

#[test]
fn projection_maps_the_target_to_the_viewport_center() {
    let camera = sample_camera();
    let viewport = Vec2::new(800.0, 400.0);
    let center = camera.project_to_screen(Vec3::ZERO, viewport).unwrap();
    assert!((center - Vec2::new(400.0, 200.0)).length() < 1e-2);
    // Up in the world is up on the screen (smaller Y), +X is to the right.
    assert!(camera.project_to_screen(Vec3::new(0.0, 0.0, 50.0), viewport).unwrap().y < 200.0);
    assert!(camera.project_to_screen(Vec3::new(50.0, 0.0, 0.0), viewport).unwrap().x > 400.0);
    // Behind the camera.
    assert_eq!(camera.project_to_screen(Vec3::new(0.0, -5000.0, 0.0), viewport), None);
}

#[test]
fn depth_runs_from_zero_to_one() {
    let projection = PerspectiveProjection::game_default(1.0);
    let matrix = projection.projection_matrix();
    let near = matrix.project_point3(Vec3::new(0.0, 0.0, -projection.near_plane));
    let far = matrix.project_point3(Vec3::new(0.0, 0.0, -projection.far_plane));
    assert!(near.z.abs() < 1e-4 && (far.z - 1.0).abs() < 1e-4);
}

#[test]
fn framing_shows_the_whole_box() {
    let mut projection = PerspectiveProjection::game_default(1.0);
    projection.set_viewport_size(400, 800);
    assert_eq!(projection.aspect_ratio, 0.5);
    let (minimum, maximum) = (Vec3::new(-100.0, -50.0, 0.0), Vec3::new(100.0, 50.0, 300.0));
    let controller = OrbitCameraController::framing_bounds(minimum, maximum, &projection);
    assert_close(controller.target, Vec3::new(0.0, 0.0, 150.0));
    let camera = Camera { pose: controller.pose(), projection };
    let viewport = Vec2::new(400.0, 800.0);
    for corner in 0..8 {
        let point = Vec3::new(if corner & 1 == 0 { minimum.x } else { maximum.x }, if corner & 2 == 0 { minimum.y } else { maximum.y }, if corner & 4 == 0 { minimum.z } else { maximum.z });
        let pixel = camera.project_to_screen(point, viewport).unwrap();
        assert!((0.0..=viewport.x).contains(&pixel.x) && (0.0..=viewport.y).contains(&pixel.y), "{point} -> {pixel}");
    }
}
