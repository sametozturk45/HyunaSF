//! The glyph atlas: one 8 bit coverage image that every rasterized glyph is packed into, row by row. Pure CPU code;
//! the text pass uploads [`GlyphAtlas::coverage`] to a texture whenever [`GlyphAtlas::take_changed`] says so.

use std::collections::HashMap;

/// A glyph as the rasterizer returns it.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct RasterizedGlyph {
    pub width: u32,
    pub height: u32,
    /// `width * height` coverage values (0 = empty, 255 = solid), rows top to bottom.
    pub coverage: Vec<u8>,
    /// From the pen position to the bitmap's left edge.
    pub bearing_left: f32,
    /// From the baseline up to the bitmap's bottom edge (negative for descenders).
    pub bearing_bottom: f32,
    /// How far the pen moves after this glyph.
    pub advance: f32,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct LineMetrics {
    /// From the top of a line down to its baseline.
    pub ascent: f32,
    /// From one baseline to the next.
    pub line_height: f32,
}

/// Anything that turns characters into coverage bitmaps. [`FontFace`](super::font_face::FontFace) is the real one.
pub trait GlyphRasterizer {
    fn rasterize(&self, character: char, size_pixels: f32) -> RasterizedGlyph;
    fn line_metrics(&self, size_pixels: f32) -> LineMetrics;
}

/// Where a glyph sits in the atlas and how to place it on a line.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct AtlasGlyph {
    /// Top left texel in the atlas.
    pub atlas_left: u32,
    pub atlas_top: u32,
    /// Zero for characters without ink (space).
    pub width: u32,
    pub height: u32,
    pub bearing_left: f32,
    pub bearing_bottom: f32,
    pub advance: f32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
struct GlyphKey {
    character: char,
    /// Font size in tenths of a pixel, so nearly equal sizes share glyphs.
    size_tenths: u32,
}

pub struct GlyphAtlas {
    width: u32,
    height: u32,
    coverage: Vec<u8>,
    glyphs: HashMap<GlyphKey, AtlasGlyph>,
    /// Where the next glyph goes: glyphs fill a row left to right, then a new row starts below the tallest one.
    row_left: u32,
    row_top: u32,
    row_height: u32,
    changed: bool,
    full: bool,
}

impl GlyphAtlas {
    /// Empty texels around every glyph, so neighbours never bleed into each other when filtered.
    const PADDING: u32 = 1;

    pub fn new(width: u32, height: u32) -> Self {
        Self { width, height, coverage: vec![0; (width * height) as usize], glyphs: HashMap::new(), row_left: Self::PADDING, row_top: Self::PADDING, row_height: 0, changed: true, full: false }
    }

    pub fn width(&self) -> u32 {
        self.width
    }

    pub fn height(&self) -> u32 {
        self.height
    }

    /// `width * height` coverage values, rows top to bottom.
    pub fn coverage(&self) -> &[u8] {
        &self.coverage
    }

    pub fn glyph_count(&self) -> usize {
        self.glyphs.len()
    }

    /// True once after the image changed; the caller then uploads it again.
    pub fn take_changed(&mut self) -> bool {
        std::mem::take(&mut self.changed)
    }

    /// A glyph did not fit since the last [`clear`](Self::clear).
    pub fn is_full(&self) -> bool {
        self.full
    }

    /// Forgets every glyph. Called between frames when the atlas filled up; glyphs in use are rasterized again.
    pub fn clear(&mut self) {
        self.coverage.fill(0);
        self.glyphs.clear();
        (self.row_left, self.row_top, self.row_height) = (Self::PADDING, Self::PADDING, 0);
        self.changed = true;
        self.full = false;
    }

    /// The glyph for `character` at `size_pixels`, rasterizing and packing it on first use. `None` when the atlas has
    /// no room left (the character is skipped this frame).
    pub fn glyph(&mut self, rasterizer: &dyn GlyphRasterizer, character: char, size_pixels: f32) -> Option<AtlasGlyph> {
        let key = GlyphKey { character, size_tenths: (size_pixels * 10.0).round().max(1.0) as u32 };
        if let Some(glyph) = self.glyphs.get(&key) {
            return Some(*glyph);
        }
        let rasterized = rasterizer.rasterize(character, key.size_tenths as f32 / 10.0);
        let has_ink = rasterized.width > 0 && rasterized.height > 0 && rasterized.coverage.len() == (rasterized.width * rasterized.height) as usize;
        let (atlas_left, atlas_top) = if has_ink {
            let Some(place) = self.allocate(rasterized.width, rasterized.height) else {
                self.full = true;
                return None;
            };
            for row in 0..rasterized.height {
                let source = (row * rasterized.width) as usize;
                let destination = ((place.1 + row) * self.width + place.0) as usize;
                self.coverage[destination..destination + rasterized.width as usize].copy_from_slice(&rasterized.coverage[source..source + rasterized.width as usize]);
            }
            self.changed = true;
            place
        } else {
            (0, 0)
        };
        let glyph = AtlasGlyph {
            atlas_left,
            atlas_top,
            width: if has_ink { rasterized.width } else { 0 },
            height: if has_ink { rasterized.height } else { 0 },
            bearing_left: rasterized.bearing_left,
            bearing_bottom: rasterized.bearing_bottom,
            advance: rasterized.advance,
        };
        self.glyphs.insert(key, glyph);
        Some(glyph)
    }

    /// Reserves a `width` x `height` rectangle and returns its top left texel.
    fn allocate(&mut self, width: u32, height: u32) -> Option<(u32, u32)> {
        if width + 2 * Self::PADDING > self.width {
            return None;
        }
        if self.row_left + width + Self::PADDING > self.width {
            self.row_top += self.row_height + Self::PADDING;
            self.row_left = Self::PADDING;
            self.row_height = 0;
        }
        if self.row_top + height + Self::PADDING > self.height {
            return None;
        }
        let place = (self.row_left, self.row_top);
        self.row_left += width + Self::PADDING;
        self.row_height = self.row_height.max(height);
        Some(place)
    }
}

#[cfg(test)]
#[path = "../../../../../tests/unit/client/render/text/glyph_atlas.rs"]
pub(crate) mod tests;
