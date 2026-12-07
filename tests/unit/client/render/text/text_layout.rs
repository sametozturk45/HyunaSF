//! Unit tests of `src/client/render/src/text/text_layout.rs`; compiled into that module as its `tests` child.

use super::super::glyph_atlas::tests::BlockRasterizer;
use super::*;

#[test]
fn glyphs_advance_along_the_baseline() {
    let mut atlas = GlyphAtlas::new(64, 64);
    let quads = layout_text(&mut atlas, &BlockRasterizer, "ab", [10.0, 20.0], 8.0);
    assert_eq!(quads.len(), 2);
    // Baseline at 20 + ascent 8; the 4 pixel block sits on it, one pixel right of the pen.
    assert_eq!((quads[0].left, quads[0].top, quads[0].right, quads[0].bottom), (11.0, 24.0, 15.0, 28.0));
    assert_eq!(quads[1].left, 19.0);
    assert_eq!((quads[0].atlas_left, quads[0].atlas_top, quads[0].atlas_right, quads[0].atlas_bottom), (1, 1, 5, 5));
}

#[test]
fn spaces_advance_without_a_quad_and_newlines_start_a_line() {
    let mut atlas = GlyphAtlas::new(64, 64);
    let quads = layout_text(&mut atlas, &BlockRasterizer, "a b\r\nc", [0.0, 0.0], 8.0);
    assert_eq!(quads.len(), 3);
    assert_eq!(quads[1].left, 17.0);
    assert_eq!((quads[2].left, quads[2].bottom), (1.0, 20.0));
}

#[test]
fn measuring_reports_the_widest_line() {
    let mut atlas = GlyphAtlas::new(64, 64);
    assert_eq!(measure_text(&mut atlas, &BlockRasterizer, "abc\nab", 8.0), [24.0, 24.0]);
    assert_eq!(measure_text(&mut atlas, &BlockRasterizer, "", 8.0), [0.0, 12.0]);
}

#[test]
fn a_full_atlas_skips_characters_instead_of_failing() {
    let mut atlas = GlyphAtlas::new(8, 8);
    let quads = layout_text(&mut atlas, &BlockRasterizer, "ab", [0.0, 0.0], 8.0);
    assert_eq!(quads.len(), 1);
    assert!(atlas.is_full());
}
