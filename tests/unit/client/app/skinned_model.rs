//! Unit tests of `src/client/app/src/skinned_model.rs`; compiled into that module as its `tests` child.

use super::*;

#[test]
fn vertices_carry_their_bones_and_rigid_ones_follow_the_first() {
    let mesh = ModelMesh {
        positions: vec![[1.0, 2.0, 3.0], [4.0, 5.0, 6.0]],
        normals: vec![[1.0, 0.0, 0.0]],
        texture_coordinates: vec![[0.25, 0.75]],
        bone_indices: vec![[3, 1, 0, 0]],
        bone_weights: vec![[0.75, 0.25, 0.0, 0.0]],
        ..ModelMesh::default()
    };
    let vertices = skinned_mesh_vertices(&mesh);
    assert_eq!(vertices[0], SkinnedMeshVertex { position: [1.0, 2.0, 3.0], normal: [1.0, 0.0, 0.0], texture_coordinates: [0.25, 0.75], bone_indices: [3, 1, 0, 0], bone_weights: [0.75, 0.25, 0.0, 0.0] });
    assert_eq!(vertices[1], SkinnedMeshVertex { position: [4.0, 5.0, 6.0], normal: [0.0, 0.0, 1.0], texture_coordinates: [0.0, 0.0], bone_indices: [0; 4], bone_weights: [1.0, 0.0, 0.0, 0.0] });
}
