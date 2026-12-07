//! Unit tests of `src/client/render/src/draw_list.rs`; compiled into that module as its `tests` child.

use super::*;

#[test]
fn only_cutout_materials_discard() {
    assert_eq!(AlphaMode::Opaque.cutoff(), 0.0);
    assert_eq!(AlphaMode::Cutout { threshold: 0.5 }.cutoff(), 0.5);
}

#[test]
fn text_defaults_to_white_with_a_shadow() {
    let draw = TextDraw::new("Merhaba", [4.0, 8.0], 14.0).with_color([1.0, 0.0, 0.0, 1.0]);
    assert_eq!((draw.text.as_str(), draw.color, draw.shadow_color), ("Merhaba", [1.0, 0.0, 0.0, 1.0], Some(TextDraw::SHADOW_BLACK)));
}
