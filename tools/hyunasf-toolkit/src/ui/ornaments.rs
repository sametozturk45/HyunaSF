//! The ornaments of the game's modern theme, painted the way the game places them: stone windows with bronze corners, the
//! crest, the line with a gem in its middle. The pictures are the theme's own files, built into the program. The theme's
//! stone texture is left out on purpose (user's wish, 2026-12-25): areas are plain colour runs.
//!
//! The textures are created once ([`install`]) and kept in egui's memory, so every painter reaches them.

use std::sync::Arc;

use anyhow::{Context, Result};
use eframe::egui::{self, Color32, ColorImage, Mesh, Pos2, Rect, Shape, Stroke, StrokeKind, TextureHandle, TextureOptions, Vec2};
use eframe::epaint::{Shadow, Vertex};
use hyunasf_tools::client_assets::DecodedImage;

use super::theme::{Gradient, Palette};

/// Side of a corner piece, as `.corner` of the theme.
const CORNER_SIDE: f32 = 26.0;
/// How far a corner piece stands out of its window.
const CORNER_OVERHANG: f32 = 2.0;
/// Size of the crest on a window's upper edge.
const CREST_SIZE: Vec2 = Vec2::new(132.0, 18.0);
const GEM_SIDE: f32 = 9.0;

struct Ornaments {
    /// Top left, top right, bottom left, bottom right.
    corners: [TextureHandle; 4],
    crest: TextureHandle,
    gem: TextureHandle,
    line_from_left: TextureHandle,
    line_from_right: TextureHandle,
    seal: TextureHandle,
}

fn storage_id() -> egui::Id {
    egui::Id::unique("modern_theme_ornaments")
}

/// Creates the textures; called once at start.
pub fn install(ctx: &egui::Context) -> Result<()> {
    macro_rules! picture {
        ($name:literal, $options:expr) => {{
            let image = DecodedImage::decode(include_bytes!(concat!("../../../../src/client/app/themes/modern/assets/", $name)), $name).context($name)?;
            ctx.load_texture($name, ColorImage::from_rgba_unmultiplied([image.width as usize, image.height as usize], &image.rgba), $options)
        }};
    }
    let ornaments = Ornaments {
        corners: [
            picture!("corner-top-left.png", TextureOptions::LINEAR),
            picture!("corner-top-right.png", TextureOptions::LINEAR),
            picture!("corner-bottom-left.png", TextureOptions::LINEAR),
            picture!("corner-bottom-right.png", TextureOptions::LINEAR),
        ],
        crest: picture!("crest.png", TextureOptions::LINEAR),
        gem: picture!("gem.png", TextureOptions::LINEAR),
        line_from_left: picture!("line-from-left.png", TextureOptions::LINEAR),
        line_from_right: picture!("line-from-right.png", TextureOptions::LINEAR),
        seal: picture!("seal.png", TextureOptions::LINEAR.with_mipmap_mode(Some(egui::TextureFilter::Linear))),
    };
    ctx.data_mut(|data| data.insert_temp(storage_id(), Arc::new(ornaments)));
    Ok(())
}

fn ornaments(ctx: &egui::Context) -> Option<Arc<Ornaments>> {
    ctx.data(|data| data.get_temp(storage_id()))
}

/// The whole picture in `rect`.
fn picture(texture: &TextureHandle, rect: Rect, tint: Color32) -> Shape {
    Shape::image(texture.id(), rect, Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)), tint)
}

/// A rectangle filled from top to bottom with a colour run.
pub fn gradient(rect: Rect, colors: Gradient) -> Shape {
    let mut mesh = Mesh::default();
    for (position, color) in [(rect.left_top(), colors.top), (rect.right_top(), colors.top), (rect.right_bottom(), colors.bottom), (rect.left_bottom(), colors.bottom)] {
        mesh.vertices.push(Vertex { pos: position, uv: egui::epaint::WHITE_UV, color });
    }
    mesh.indices = vec![0, 1, 2, 0, 2, 3];
    Shape::mesh(mesh)
}

/// A stone window as the game draws it: shadow, stone, a thin line around it.
pub fn stone_window(palette: &Palette, rect: Rect, shadow_blur: u8) -> Shape {
    let shadow = Shadow { offset: [0, 6], blur: shadow_blur, spread: 0, color: palette.shadow };
    Shape::Vec(vec![shadow.as_shape(rect, 0.0).into(), gradient(rect, palette.stone), Shape::rect_stroke(rect, 0.0, Stroke::new(1.0, palette.border), StrokeKind::Inside)])
}

/// The four bronze corner pieces around `rect`, `strength` 0 ..= 1.
pub fn corners(ctx: &egui::Context, rect: Rect, strength: f32) -> Shape {
    let Some(ornaments) = ornaments(ctx) else { return Shape::Noop };
    // In a small box the pieces would meet: they shrink to a third of the shorter side.
    let side = CORNER_SIDE.min(rect.width().min(rect.height()) / 3.0);
    let outer = rect.expand(CORNER_OVERHANG);
    let size = Vec2::splat(side);
    let places = [outer.left_top(), outer.right_top() - egui::vec2(side, 0.0), outer.left_bottom() - egui::vec2(0.0, side), outer.right_bottom() - size];
    Shape::Vec(ornaments.corners.iter().zip(places).map(|(corner, place)| picture(corner, Rect::from_min_size(place, size), Color32::WHITE.gamma_multiply(strength))).collect())
}

/// The crest, centred on the horizontal line at `center`.
pub fn crest(ctx: &egui::Context, center: Pos2) -> Shape {
    ornaments(ctx).map_or(Shape::Noop, |ornaments| picture(&ornaments.crest, Rect::from_center_size(center, CREST_SIZE), Color32::WHITE))
}

/// The gem alone.
pub fn gem(ctx: &egui::Context, center: Pos2) -> Shape {
    ornaments(ctx).map_or(Shape::Noop, |ornaments| picture(&ornaments.gem, Rect::from_center_size(center, Vec2::splat(GEM_SIDE)), Color32::WHITE))
}

/// The round seal, the ToolKit's mark.
pub fn seal(ctx: &egui::Context, rect: Rect) -> Shape {
    ornaments(ctx).map_or(Shape::Noop, |ornaments| picture(&ornaments.seal, rect, Color32::WHITE))
}

/// A line that grows from both ends towards a gem in the middle (`.divider` of the theme).
pub fn divider(ctx: &egui::Context, rect: Rect) -> Shape {
    let Some(ornaments) = ornaments(ctx) else { return Shape::Noop };
    let center = rect.center();
    let gap = GEM_SIDE / 2.0 + 5.0;
    let line = |left: f32, right: f32| Rect::from_min_max(egui::pos2(left, center.y - 0.5), egui::pos2(right, center.y + 0.5));
    Shape::Vec(vec![
        picture(&ornaments.line_from_left, line(rect.left(), center.x - gap), Color32::WHITE),
        gem(ctx, center),
        picture(&ornaments.line_from_right, line(center.x + gap, rect.right()), Color32::WHITE),
    ])
}
