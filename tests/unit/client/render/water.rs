//! Unit tests of `src/client/render/src/water.rs`; compiled into that module as its `tests` child.

use super::*;

#[test]
fn layouts_match_the_shader() {
    assert_eq!(size_of::<WaterVertex>(), 16);
    assert_eq!(size_of::<WaterUniform>(), 32);
}
