//! Unit tests of `src/client/render/src/particle.rs`; compiled into that module as its `tests` child.

use super::*;

/// A camera on the -Y side looking toward +Y: right on screen is +X, up is +Z.
fn camera_looking_along_y() -> CameraAxes {
    CameraAxes::of(&CameraPose { eye: Vec3::new(0.0, -1000.0, 0.0), target: Vec3::ZERO, up: Vec3::Z })
}

fn quad(rotation_degrees: f32) -> ParticleQuad {
    ParticleQuad { position: Vec3::new(10.0, 20.0, 30.0), half_size: [8.0, 5.0], rotation_degrees, color: [1.0; 4], movement: Vec3::ZERO }
}

fn assert_close(actual: Vec3, expected: Vec3) {
    assert!((actual - expected).length() < 1e-3, "{actual} is not {expected}");
}

#[test]
fn the_vertex_layout_matches_the_shader() {
    assert_eq!(size_of::<ParticleVertex>(), 40);
}

#[test]
fn the_camera_cross_points_to_the_left_of_the_screen() {
    let camera = camera_looking_along_y();
    assert_close(camera.view, Vec3::Y);
    assert_close(camera.cross, Vec3::NEG_X);
    assert_close(camera.up, Vec3::Z);
}

#[test]
fn an_unturned_camera_facing_quad_shows_its_texture_upright() {
    let quad = quad(0.0);
    let (along_u, along_v) = quad_axes(ParticleFacing::Camera, false, &camera_looking_along_y(), &quad, 0.0);
    // U grows to the right of the screen over the second half size, V grows downward over the first.
    assert_close(along_u, Vec3::X * 5.0);
    assert_close(along_v, Vec3::NEG_Z * 8.0);
    let corners = quad_corners(quad.position, along_u, along_v);
    // The corner with texture coordinates (0, 0) is the top left one on screen.
    assert_eq!(QUAD_TEXTURE_COORDINATES[1], [0.0, 0.0]);
    assert_close(corners[1], quad.position + Vec3::new(-5.0, 0.0, 8.0));
    assert_eq!(QUAD_TEXTURE_COORDINATES[2], [1.0, 1.0]);
    assert_close(corners[2], quad.position + Vec3::new(5.0, 0.0, -8.0));
}

#[test]
fn a_positive_rotation_turns_a_camera_facing_quad_clockwise_on_screen() {
    let (along_u, along_v) = quad_axes(ParticleFacing::Camera, false, &camera_looking_along_y(), &quad(90.0), 0.0);
    // What pointed right now points down.
    assert_close(along_u, Vec3::NEG_Z * 5.0);
    assert_close(along_v, Vec3::NEG_X * 8.0);
}

#[test]
fn a_camera_facing_quad_stays_perpendicular_to_the_view_from_any_side() {
    let camera = CameraAxes::of(&CameraPose { eye: Vec3::new(300.0, -200.0, 500.0), target: Vec3::new(10.0, 0.0, 40.0), up: Vec3::Z });
    for rotation_degrees in [0.0, 33.0, 200.0] {
        let (along_u, along_v) = quad_axes(ParticleFacing::Camera, false, &camera, &quad(rotation_degrees), 0.0);
        assert!(along_u.dot(camera.view).abs() < 1e-3 && along_v.dot(camera.view).abs() < 1e-3);
        assert!(along_u.dot(along_v).abs() < 1e-3);
        assert!((along_u.length() - 5.0).abs() < 1e-3 && (along_v.length() - 8.0).abs() < 1e-3);
    }
}

#[test]
fn an_upright_quad_keeps_one_side_vertical_whatever_the_camera_pitch() {
    let camera = CameraAxes::of(&CameraPose { eye: Vec3::new(0.0, -500.0, 800.0), target: Vec3::ZERO, up: Vec3::Z });
    let (along_u, along_v) = quad_axes(ParticleFacing::AroundVertical, false, &camera, &quad(0.0), 0.0);
    assert_close(along_u, Vec3::Z * 5.0);
    assert_close(along_v, Vec3::X * 8.0);
}

#[test]
fn a_lying_quad_is_flat_on_the_ground() {
    for rotation_degrees in [0.0, 45.0, 180.0] {
        let (along_u, along_v) = quad_axes(ParticleFacing::Lying, false, &camera_looking_along_y(), &quad(rotation_degrees), 0.0);
        assert!(along_u.z.abs() < 1e-5 && along_v.z.abs() < 1e-5);
        assert!(along_u.dot(along_v).abs() < 1e-3);
    }
    let (along_u, along_v) = quad_axes(ParticleFacing::Lying, false, &camera_looking_along_y(), &quad(0.0), 0.0);
    assert_close(along_u, Vec3::X * 5.0);
    assert_close(along_v, Vec3::NEG_Y * 8.0);
}

#[test]
fn many_faced_particles_are_drawn_as_several_turned_quads() {
    assert_eq!(ParticleFacing::Camera.face_turns_degrees().len(), 1);
    assert_eq!(ParticleFacing::TwoFaces.face_turns_degrees(), &[-30.0, 30.0]);
    assert_eq!(ParticleFacing::ThreeFaces.face_turns_degrees(), &[0.0, -60.0, 60.0]);
    let camera = camera_looking_along_y();
    let (unturned_u, unturned_v) = quad_axes(ParticleFacing::ThreeFaces, false, &camera, &quad(0.0), 0.0);
    let (turned_u, turned_v) = quad_axes(ParticleFacing::ThreeFaces, false, &camera, &quad(0.0), 60.0);
    // The vertical side stays, the level one turns around it.
    assert_close(turned_u, unturned_u);
    assert!((turned_v.angle_between(unturned_v).to_degrees() - 60.0).abs() < 1e-2);
    let mut vertices = Vec::new();
    append_draw_vertices(&mut vertices, &camera, ParticleBlend::ALPHA, ParticleColorOperation::Modulate, ParticleFacing::ThreeFaces, false, &[quad(0.0), quad(0.0)]);
    assert_eq!(vertices.len(), 2 * 3 * 6);
}

#[test]
fn a_stretched_quad_points_along_its_movement() {
    let camera = camera_looking_along_y();
    let moving = ParticleQuad { movement: Vec3::new(0.0, 0.0, 3.0), ..quad(0.0) };
    let (along_u, along_v) = quad_axes(ParticleFacing::Camera, true, &camera, &moving, 0.0);
    assert_close(along_u, Vec3::Z * (1.0 + 4f32.ln()) * 5.0);
    assert_close(along_v.normalize(), Vec3::X);
    // A particle that stands still points up.
    let (resting_u, _) = quad_axes(ParticleFacing::Camera, true, &camera, &quad(0.0), 0.0);
    assert_close(resting_u, Vec3::Z * 5.0);
}

#[test]
fn direct3d_blend_numbers_are_mapped_with_the_old_clients_replacements() {
    assert_eq!(ParticleBlend::from_direct3d(5, 6), ParticleBlend::ALPHA);
    assert_eq!(ParticleBlend::from_direct3d(5, 2), ParticleBlend::ADDITIVE_ALPHA);
    assert_eq!(ParticleBlend::from_direct3d(2, 2), ParticleBlend::ADDITIVE);
    assert_eq!(ParticleBlend::from_direct3d(8, 7), ParticleBlend::ADDITIVE_ALPHA);
    assert_eq!(ParticleBlend::from_direct3d(1, 3), ParticleBlend { source: ParticleBlendFactor::Zero, destination: ParticleBlendFactor::SourceColor });
    assert_eq!(ParticleBlend::from_direct3d(0, 99), ParticleBlend::ALPHA);
    assert!(!ParticleBlend::ALPHA.fog_fades_color());
    assert!(ParticleBlend::ADDITIVE.fog_fades_color());
}

#[test]
fn the_color_operation_and_the_fog_flag_travel_in_the_vertex_mode() {
    assert_eq!(ParticleColorOperation::from_direct3d(4), ParticleColorOperation::Modulate);
    assert_eq!(ParticleColorOperation::from_direct3d(7), ParticleColorOperation::Add);
    assert_eq!(ParticleColorOperation::from_direct3d(1), ParticleColorOperation::Modulate);
    let mut vertices = Vec::new();
    append_draw_vertices(&mut vertices, &camera_looking_along_y(), ParticleBlend::ADDITIVE, ParticleColorOperation::Add, ParticleFacing::Camera, false, &[quad(0.0)]);
    assert_eq!(vertices.len(), 6);
    assert!(vertices.iter().all(|vertex| vertex.mode == 7 | MODE_FOG_FADES_COLOR));
    assert_eq!(vertices[0].texture_coordinates, [0.0, 1.0]);
}

#[test]
fn the_triangles_of_an_effect_are_drawn_where_they_are() {
    let corner = |x: f32| EffectCorner { position: Vec3::new(x, 2.0, 3.0), texture_coordinates: [x, -0.5] };
    let triangles = EffectTriangles { corners: vec![corner(0.0), corner(1.0), corner(2.0)], color: [1.0, 0.5, 0.25, 0.75] };
    let mut vertices = Vec::new();
    append_effect_triangles(&mut vertices, ParticleBlend::ADDITIVE, ParticleColorOperation::SelectParticleColor, &triangles);
    assert_eq!(vertices.len(), 3);
    assert_eq!(vertices[1], ParticleVertex { position: [1.0, 2.0, 3.0], texture_coordinates: [1.0, -0.5], color: [1.0, 0.5, 0.25, 0.75], mode: 2 | MODE_FOG_FADES_COLOR });
}
