//! Unit tests of `src/client/render/src/sky_box.rs`; compiled into that module as its `tests` child.

use super::*;

#[test]
fn the_uniform_matches_the_shader_layout_and_marks_the_drawn_faces() {
    assert_eq!(size_of::<SkyBoxUniform>(), 32);
    let no_faces = SkyBoxDescription { half_extents: Vec3::new(3.0, 2.0, 1.0), faces: [None; SKY_BOX_FACE_COUNT] };
    assert_eq!(SkyBoxUniform::from_description(&no_faces), SkyBoxUniform { half_extents: [3.0, 2.0, 1.0, 0.0], drawn_faces: [0; 4] });
}
