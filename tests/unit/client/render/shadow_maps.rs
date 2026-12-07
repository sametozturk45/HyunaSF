//! Unit tests of `src/client/render/src/shadow_maps.rs`; compiled into that module as its `tests` child.

use super::*;

#[test]
fn the_light_uniform_matches_the_shader_layout() {
    assert_eq!(size_of::<ShadowLightUniform>(), 64);
}
