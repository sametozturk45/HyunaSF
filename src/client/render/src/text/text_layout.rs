//! Turning a string into positioned glyph rectangles. Pure: no GPU, no font file.

use super::glyph_atlas::{GlyphAtlas, GlyphRasterizer};

/// One glyph to draw: where on the surface (pixels, origin top left, Y down) and which atlas texels.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct GlyphQuad {
    pub left: f32,
    pub top: f32,
    pub right: f32,
    pub bottom: f32,
    pub atlas_left: u32,
    pub atlas_top: u32,
    pub atlas_right: u32,
    pub atlas_bottom: u32,
}

/// Lays `text` out from `origin` (top left corner of the first line), left to right, starting a new line at every
/// `\n`. Glyphs are snapped to whole pixels so they stay sharp. Characters the atlas has no room for are skipped.
pub fn layout_text(atlas: &mut GlyphAtlas, rasterizer: &dyn GlyphRasterizer, text: &str, origin: [f32; 2], size_pixels: f32) -> Vec<GlyphQuad> {
    let metrics = rasterizer.line_metrics(size_pixels);
    let mut quads = Vec::with_capacity(text.len());
    let mut pen = origin[0];
    let mut baseline = origin[1] + metrics.ascent;
    for character in text.chars() {
        match character {
            '\n' => {
                pen = origin[0];
                baseline += metrics.line_height;
                continue;
            }
            '\r' => continue,
            _ => {}
        }
        let Some(glyph) = atlas.glyph(rasterizer, character, size_pixels) else { continue };
        if glyph.width > 0 {
            let left = (pen + glyph.bearing_left).round();
            let bottom = (baseline - glyph.bearing_bottom).round();
            quads.push(GlyphQuad {
                left,
                top: bottom - glyph.height as f32,
                right: left + glyph.width as f32,
                bottom,
                atlas_left: glyph.atlas_left,
                atlas_top: glyph.atlas_top,
                atlas_right: glyph.atlas_left + glyph.width,
                atlas_bottom: glyph.atlas_top + glyph.height,
            });
        }
        pen += glyph.advance;
    }
    quads
}

/// Width of the widest line and total height of `text`, in pixels. Interface code sizes and aligns labels with this.
pub fn measure_text(atlas: &mut GlyphAtlas, rasterizer: &dyn GlyphRasterizer, text: &str, size_pixels: f32) -> [f32; 2] {
    let metrics = rasterizer.line_metrics(size_pixels);
    let mut widest: f32 = 0.0;
    let mut line_count = 0;
    for line in text.split('\n') {
        let width: f32 = line.chars().filter(|character| *character != '\r').filter_map(|character| atlas.glyph(rasterizer, character, size_pixels)).map(|glyph| glyph.advance).sum();
        widest = widest.max(width);
        line_count += 1;
    }
    [widest, line_count as f32 * metrics.line_height]
}

#[cfg(test)]
#[path = "../../../../../tests/unit/client/render/text/text_layout.rs"]
mod tests;
