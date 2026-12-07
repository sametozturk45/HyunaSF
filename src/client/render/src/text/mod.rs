//! Text for the interface overlay: a font is rasterized into an atlas of glyph coverage, strings are laid out as
//! glyph rectangles. Both are pure and tested without a GPU; the interface pass
//! ([`crate::interface_pass`]) draws the rectangles.

pub mod font_face;
pub mod glyph_atlas;
pub mod text_layout;
