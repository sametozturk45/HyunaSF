//! Unit tests of `src/client/render/src/text/glyph_atlas.rs`; compiled into that module as its `tests` child.

use super::*;

/// A rasterizer for tests: every character is a solid block as wide and tall as half the font size (rounded down),
/// sitting on the baseline, with an advance of the full font size. A space has no ink.
pub(crate) struct BlockRasterizer;

impl GlyphRasterizer for BlockRasterizer {
    fn rasterize(&self, character: char, size_pixels: f32) -> RasterizedGlyph {
        let side = if character == ' ' { 0 } else { (size_pixels / 2.0) as u32 };
        RasterizedGlyph { width: side, height: side, coverage: vec![character as u8; (side * side) as usize], bearing_left: 1.0, bearing_bottom: 0.0, advance: size_pixels }
    }

    fn line_metrics(&self, size_pixels: f32) -> LineMetrics {
        LineMetrics { ascent: size_pixels, line_height: size_pixels * 1.5 }
    }
}

#[test]
fn glyphs_are_packed_in_rows_and_cached() {
    let mut atlas = GlyphAtlas::new(16, 16);
    assert!(atlas.take_changed());
    let first = atlas.glyph(&BlockRasterizer, 'a', 8.0).unwrap();
    let second = atlas.glyph(&BlockRasterizer, 'b', 8.0).unwrap();
    assert_eq!((first.atlas_left, first.atlas_top, first.width, first.height), (1, 1, 4, 4));
    assert_eq!((second.atlas_left, second.atlas_top), (6, 1));
    // The third 4 pixel glyph still fits in the first row (11..15), the fourth starts the next row.
    assert_eq!(atlas.glyph(&BlockRasterizer, 'c', 8.0).unwrap().atlas_left, 11);
    let fourth = atlas.glyph(&BlockRasterizer, 'd', 8.0).unwrap();
    assert_eq!((fourth.atlas_left, fourth.atlas_top), (1, 6));
    assert!(atlas.take_changed());
    assert_eq!(atlas.glyph(&BlockRasterizer, 'a', 8.0), Some(first));
    assert!(!atlas.take_changed());
    assert_eq!(atlas.glyph_count(), 4);
    // The pixels landed where the glyph says, and the padding stayed empty.
    assert_eq!(atlas.coverage()[16 + 1], b'a');
    assert_eq!(atlas.coverage()[16 + 5], 0);
    assert_eq!(atlas.coverage()[16 * 4 + 6], b'b');
}

#[test]
fn sizes_have_their_own_glyphs() {
    let mut atlas = GlyphAtlas::new(64, 64);
    let small = atlas.glyph(&BlockRasterizer, 'a', 8.0).unwrap();
    let large = atlas.glyph(&BlockRasterizer, 'a', 16.0).unwrap();
    assert_eq!((small.width, large.width), (4, 8));
    assert_eq!(atlas.glyph(&BlockRasterizer, 'a', 8.04), Some(small));
}

#[test]
fn characters_without_ink_take_no_room() {
    let mut atlas = GlyphAtlas::new(8, 8);
    atlas.take_changed();
    let space = atlas.glyph(&BlockRasterizer, ' ', 8.0).unwrap();
    assert_eq!((space.width, space.height, space.advance), (0, 0, 8.0));
    assert!(!atlas.take_changed());
}

#[test]
fn a_full_atlas_reports_it_and_recovers_after_clearing() {
    let mut atlas = GlyphAtlas::new(8, 8);
    assert!(atlas.glyph(&BlockRasterizer, 'a', 8.0).is_some());
    assert_eq!(atlas.glyph(&BlockRasterizer, 'b', 8.0), None);
    assert!(atlas.is_full());
    // Wider than the atlas itself.
    assert_eq!(atlas.glyph(&BlockRasterizer, 'c', 40.0), None);
    atlas.clear();
    assert!(!atlas.is_full() && atlas.glyph_count() == 0 && atlas.coverage().iter().all(|value| *value == 0));
    assert!(atlas.glyph(&BlockRasterizer, 'b', 8.0).is_some());
}
