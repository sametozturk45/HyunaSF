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

#[test]
fn a_body_casts_a_shadow_from_half_solid_on() {
    let tint = |opacity: f32| [1.0, 1.0, 1.0, opacity];
    assert!(is_solid(&MeshDraw::UNTINTED) && casts_shadow(&MeshDraw::UNTINTED));
    assert!(!is_solid(&tint(0.5)) && casts_shadow(&tint(0.5)));
    assert!(!casts_shadow(&tint(0.49)));
}

#[test]
fn fading_bodies_are_drawn_from_the_farthest_to_the_nearest() {
    let mut draw_list = DrawList::new();
    for distance in [2.0, 9.0, 5.0] {
        draw_list.draw_fading(0.5, Vec3::Y * distance, |_| {});
    }
    draw_list.draw_fading(0.0, Vec3::ZERO, |_| panic!("nothing of an unseen body is drawn"));
    draw_list.draw_fading(1.0, Vec3::ZERO, |_| {});
    let distances: Vec<f32> = draw_list.fading_bodies_from_behind(Vec3::ZERO).iter().map(|body| body.place.y).collect();
    assert_eq!(distances, [9.0, 5.0, 2.0]);
}
