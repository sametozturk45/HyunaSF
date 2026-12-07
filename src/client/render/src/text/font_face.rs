//! A font file loaded for rasterizing.

use anyhow::{Result, anyhow};

use super::glyph_atlas::{GlyphRasterizer, LineMetrics, RasterizedGlyph};

/// One face of a TrueType / OpenType font.
pub struct FontFace {
    font: fontdue::Font,
}

impl FontFace {
    /// Parses the bytes of a `.ttf` / `.otf` file (the first face of a collection).
    pub fn from_bytes(bytes: &[u8]) -> Result<Self> {
        let font = fontdue::Font::from_bytes(bytes, fontdue::FontSettings::default()).map_err(|error| anyhow!("yazı tipi okunamadı: {error}"))?;
        Ok(Self { font })
    }

    /// Whether the font can draw `character` (otherwise its "missing glyph" box is drawn).
    pub fn has_glyph(&self, character: char) -> bool {
        self.font.lookup_glyph_index(character) != 0
    }

    /// The font's own name, when the file carries one.
    pub fn name(&self) -> Option<&str> {
        self.font.name()
    }
}

impl GlyphRasterizer for FontFace {
    fn rasterize(&self, character: char, size_pixels: f32) -> RasterizedGlyph {
        let (metrics, coverage) = self.font.rasterize(character, size_pixels);
        RasterizedGlyph { width: metrics.width as u32, height: metrics.height as u32, coverage, bearing_left: metrics.xmin as f32, bearing_bottom: metrics.ymin as f32, advance: metrics.advance_width }
    }

    fn line_metrics(&self, size_pixels: f32) -> LineMetrics {
        match self.font.horizontal_line_metrics(size_pixels) {
            Some(metrics) => LineMetrics { ascent: metrics.ascent, line_height: metrics.new_line_size },
            // A font without a horizontal header: reasonable proportions of the em square.
            None => LineMetrics { ascent: size_pixels * 0.8, line_height: size_pixels * 1.2 },
        }
    }
}
