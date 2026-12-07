//! Unit tests of `src/client/render/src/skinned_mesh_pass.rs`; compiled into that module as its `tests` child.

use super::*;

fn matrix(value: f32) -> BoneMatrix {
    [[value; 4]; 4]
}

#[test]
fn palettes_are_laid_out_in_draw_order_and_shared_slices_are_stored_once() {
    let body = [matrix(1.0), matrix(2.0), matrix(3.0)];
    let hair = [matrix(4.0)];
    // Two material parts of the body, the hair, a mesh without a pose, and the body once more.
    let layout = BonePaletteLayout::from_palettes([&body[..], &body[..], &hair[..], &[][..], &body[..]].into_iter());
    assert_eq!(layout.ranges, vec![(1, 3), (1, 3), (4, 1), (0, 1), (1, 3)]);
    assert_eq!(layout.matrices, vec![Mat4::IDENTITY.to_cols_array_2d(), matrix(1.0), matrix(2.0), matrix(3.0), matrix(4.0)]);
    // A part of a palette is a palette of its own.
    let layout = BonePaletteLayout::from_palettes([&body[..], &body[..2]].into_iter());
    assert_eq!(layout.ranges, vec![(1, 3), (4, 2)]);
    // No draws: only the identity every palette starts with.
    assert_eq!(BonePaletteLayout::from_palettes(std::iter::empty()).matrices.len(), 1);
}
