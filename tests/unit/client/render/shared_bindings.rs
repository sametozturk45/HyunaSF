//! Unit tests of `src/client/render/src/shared_bindings.rs`; compiled into that module as its `tests` child.

use super::*;

#[test]
fn strides_round_up_to_the_alignment() {
    assert_eq!(aligned_stride(160, 256), 256);
    assert_eq!(aligned_stride(256, 256), 256);
    assert_eq!(aligned_stride(257, 256), 512);
    assert_eq!(aligned_stride(160, 64), 192);
}

#[test]
fn the_frame_uniform_matches_the_shader_layout() {
    assert_eq!(size_of::<FrameUniform>(), 4 * 64 + 13 * 16);
    assert_eq!(sphere_map_shift(0.0), 0.0);
    assert!((sphere_map_shift(3.5) - 0.75).abs() < 1e-6);
}
