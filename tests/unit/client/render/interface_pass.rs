//! Unit tests of `src/client/render/src/interface_pass.rs`; compiled into that module as its `tests` child.

use super::*;

#[test]
fn the_vertex_matches_the_shader_layout() {
    assert_eq!(size_of::<InterfaceVertex>(), 64);
}

#[test]
fn a_frame_keeps_its_borders_and_stretches_its_middle() {
    // A 100 pixel wide target from a 30 texel wide picture with 10 texel borders.
    assert_eq!(frame_stops(50.0, 150.0, 0.0, 30.0, 10.0, 10.0, 1.0), [(50.0, 0.0), (60.0, 10.0), (140.0, 20.0), (150.0, 30.0)]);
    // At interface scale 2 the borders are twice as wide on the surface and read the same texels.
    assert_eq!(frame_stops(50.0, 150.0, 0.0, 30.0, 10.0, 10.0, 2.0), [(50.0, 0.0), (70.0, 10.0), (130.0, 20.0), (150.0, 30.0)]);
    // Too narrow for both borders: they share what there is.
    assert_eq!(frame_stops(0.0, 10.0, 0.0, 30.0, 10.0, 10.0, 1.0), [(0.0, 0.0), (5.0, 10.0), (5.0, 20.0), (10.0, 30.0)]);
}

#[test]
fn stretched_frame_parts_read_between_texel_centers() {
    assert_eq!(stretched_source_span((0.0, 0.0), (10.0, 10.0)), (0.0, 10.0));
    assert_eq!(stretched_source_span((10.0, 10.0), (90.0, 20.0)), (10.5, 19.5));
    assert_eq!(stretched_source_span((0.0, 3.0), (8.0, 3.5)), (3.25, 3.25));
}

#[test]
fn consecutive_draws_of_one_texture_and_clip_share_a_batch() {
    let rectangle = PixelRectangle { left: 0.0, top: 0.0, right: 4.0, bottom: 4.0 };
    let clip = Some(PixelRectangle { left: 0.0, top: 0.0, right: 2.0, bottom: 2.0 });
    let mut geometry = FrameGeometry::default();
    let plain = InterfaceQuad::colored(rectangle, [1.0; 4]);
    geometry.append_quad(&plain, None);
    geometry.append_quad(&plain, None);
    geometry.append_quad(&plain, clip);
    geometry.append(BatchTexture::GlyphAtlas, clip, |_| {});
    let ranges: Vec<Range<u32>> = geometry.batches.iter().map(|batch| batch.vertices.clone()).collect();
    assert_eq!(ranges, [0..12, 12..18]);
    // A soft edge reaches beyond the outline; a crisp one does not.
    let soft = InterfaceQuad { edge_softness: 8.0, ..plain };
    let mut geometry = FrameGeometry::default();
    geometry.append_quad(&soft, None);
    assert_eq!((geometry.vertices[0].position_pixels, geometry.vertices[0].outline), ([-8.0, -8.0], [-10.0, -10.0, 2.0, 2.0]));
}

#[test]
fn a_turned_quad_turns_around_its_middle_with_its_own_outline() {
    let rectangle = PixelRectangle { left: 10.0, top: 20.0, right: 30.0, bottom: 30.0 };
    let quarter_turn = InterfaceQuad { rotation_radians: std::f32::consts::FRAC_PI_2, ..InterfaceQuad::colored(rectangle, [1.0; 4]) };
    let mut geometry = FrameGeometry::default();
    geometry.append_quad(&quarter_turn, None);
    // The top left corner (10 left of and 5 above the middle at 20, 25) goes clockwise to the top right.
    let top_left = geometry.vertices[0];
    assert!((top_left.position_pixels[0] - 25.0).abs() < 1e-4 && (top_left.position_pixels[1] - 15.0).abs() < 1e-4, "{:?}", top_left.position_pixels);
    // Its own outline turns along: the corner is still its top left corner.
    assert_eq!(top_left.outline, [-10.0, -5.0, 10.0, 5.0]);
}

#[test]
fn a_cut_quad_is_seen_from_the_outline_that_cuts_it() {
    let rectangle = PixelRectangle { left: 0.0, top: 0.0, right: 100.0, bottom: 100.0 };
    let window = PixelRectangle { left: 40.0, top: 40.0, right: 80.0, bottom: 80.0 };
    let cut = InterfaceQuad { cut: Some(crate::draw_list::InterfaceCut { rectangle: window, corner_radius: 20.0 }), corner_radius: 3.0, edge_softness: 9.0, ..InterfaceQuad::colored(rectangle, [1.0; 4]) };
    let mut geometry = FrameGeometry::default();
    geometry.append_quad(&cut, None);
    // The quad keeps its place (no soft reach), and its corner lies 60 left of and above the window's middle; the
    // window's radius and a crisp edge shape it, not its own.
    let top_left = geometry.vertices[0];
    assert_eq!((top_left.position_pixels, top_left.outline), ([0.0, 0.0], [-60.0, -60.0, 20.0, 20.0]));
    assert_eq!((top_left.shape[0], top_left.shape[1]), (20.0, Outline::CRISP_EDGE));
    // Turned, the cut stays where it is: the corner is seen where it went.
    let turned = InterfaceQuad { rotation_radians: std::f32::consts::PI, ..cut };
    let mut geometry = FrameGeometry::default();
    geometry.append_quad(&turned, None);
    let moved = geometry.vertices[0];
    assert!((moved.position_pixels[0] - 100.0).abs() < 1e-3 && (moved.outline[0] - 40.0).abs() < 1e-3, "{moved:?}");
}
