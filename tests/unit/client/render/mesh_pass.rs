//! Unit tests of `src/client/render/src/mesh_pass.rs`; compiled into that module as its `tests` child.

use glam::{Vec3, Vec4};

use super::*;

#[test]
fn the_object_uniform_matches_the_shader_layout() {
    assert_eq!(size_of::<ObjectUniform>(), 64 + 64 + 3 * 16);
}

#[test]
fn normals_stay_perpendicular_under_uneven_scale() {
    // A surface along the X = Z diagonal, stretched four times along X: its normal must tilt toward Z.
    let model = Mat4::from_scale(Vec3::new(4.0, 1.0, 1.0));
    let surface_direction = model.transform_vector3(Vec3::new(1.0, 0.0, 1.0));
    let normal = (normal_matrix(model) * Vec4::new(-1.0, 0.0, 1.0, 0.0)).truncate();
    assert!(normal.dot(surface_direction).abs() < 1e-5);
    assert_eq!(normal_matrix(Mat4::ZERO), Mat4::IDENTITY);
}
