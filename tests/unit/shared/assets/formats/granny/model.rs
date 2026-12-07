//! Unit tests of `src/shared/assets/src/formats/granny/model.rs`; compiled into that module as its `tests` child.

use super::*;

#[test]
fn transforms_compose_and_apply() {
    // A quarter turn around Z, then a move along X.
    let half = std::f32::consts::FRAC_1_SQRT_2;
    let turn = AffineTransform::from_parts([0.0; 3], [0.0, 0.0, half, half], AffineTransform::IDENTITY.linear);
    let turned = turn.apply_to_point([1.0, 0.0, 0.0]);
    assert!((turned[0]).abs() < 1e-5 && (turned[1] - 1.0).abs() < 1e-5);
    let moved = AffineTransform::from_parts([10.0, 0.0, 0.0], [0.0, 0.0, 0.0, 1.0], AffineTransform::IDENTITY.linear);
    let both = moved.after(&turn).apply_to_point([1.0, 0.0, 0.0]);
    assert!((both[0] - 10.0).abs() < 1e-5 && (both[1] - 1.0).abs() < 1e-5);
    let scaled = AffineTransform::from_parts([0.0; 3], [0.0, 0.0, 0.0, 1.0], [[2.0, 0.0, 0.0], [0.0, 3.0, 0.0], [0.0, 0.0, 4.0]]);
    assert_eq!(scaled.apply_to_point([1.0, 1.0, 1.0]), [2.0, 3.0, 4.0]);
}

#[test]
fn normals_are_computed_from_triangles() {
    let positions = [[0.0, 0.0, 0.0], [1.0, 0.0, 0.0], [0.0, 1.0, 0.0]];
    let normals = computed_normals(&positions, &[0, 1, 2]);
    assert_eq!(normals, vec![[0.0, 0.0, 1.0]; 3]);
    // Out of range indices are skipped.
    assert_eq!(computed_normals(&positions, &[0, 1, 9]).len(), 3);
}

#[test]
fn texture_names_become_pack_paths() {
    assert_eq!(texture_pack_path("d:/ymir work/item/weapon/00010.gr2", "D:\\YMIR WORK\\item\\weapon\\weapon_chogeup_01.dds"), "d:/ymir work/item/weapon/weapon_chogeup_01.dds");
    assert_eq!(texture_pack_path("d:/ymir work/monster/wolf/wolf.gr2", "wolf.dds"), "d:/ymir work/monster/wolf/wolf.dds");
    assert_eq!(texture_pack_path("d:/ymir work/npc/a/a.gr2", "Ymir Work\\npc\\a\\a.DDS"), "d:/ymir work/npc/a/a.dds");
}

#[test]
fn bounds_and_counts() {
    let mesh = ModelMesh { positions: vec![[0.0, -1.0, 2.0], [3.0, 4.0, -5.0], [1.0, 1.0, 1.0]], indices: vec![0, 1, 2], ..ModelMesh::default() };
    let model = StaticModel { meshes: vec![mesh], ..StaticModel::default() };
    assert_eq!(model.bounds(), Some(([0.0, -1.0, -5.0], [3.0, 4.0, 2.0])));
    assert_eq!((model.vertex_count(), model.triangle_count()), (3, 1));
    assert_eq!(StaticModel::default().bounds(), None);
}
