//! Unit tests of `src/client/render/src/skinned_mesh.rs`; compiled into that module as its `tests` child.

use super::*;

#[test]
fn the_vertex_matches_the_attribute_layout() {
    // 3 + 3 + 2 floats, four byte indices, four float weights, without padding.
    assert_eq!(size_of::<SkinnedMeshVertex>(), 8 * 4 + 4 + 4 * 4);
    assert_eq!(std::mem::offset_of!(SkinnedMeshVertex, bone_indices), 32);
    assert_eq!(std::mem::offset_of!(SkinnedMeshVertex, bone_weights), 36);
}
