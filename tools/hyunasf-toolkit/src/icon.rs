//! The application icon: the SVG in `assets/` is built into the program and rasterized (pure Rust, `resvg`) for the
//! window. Wayland compositors take the icon from the desktop entry matching the application id instead; this serves
//! X11 and any place that asks the window.

use eframe::egui::IconData;
use resvg::{tiny_skia, usvg};

/// The icon source, also installed next to the desktop entry.
const ICON_SVG: &[u8] = include_bytes!("../assets/hyunasf-toolkit.svg");
/// Edge length of the rasterized window icon in pixels.
const ICON_SIZE: u32 = 128;

/// Rasterizes the icon; `None` if the SVG cannot be read (the window then keeps the default icon).
pub fn window_icon() -> Option<IconData> {
    rasterize(ICON_SVG, ICON_SIZE)
}

fn rasterize(svg: &[u8], size: u32) -> Option<IconData> {
    let tree = usvg::Tree::from_data(svg, &usvg::Options::default()).ok()?;
    let mut pixmap = tiny_skia::Pixmap::new(size, size)?;
    let source_size = tree.size();
    let transform = tiny_skia::Transform::from_scale(size as f32 / source_size.width(), size as f32 / source_size.height());
    resvg::render(&tree, transform, &mut pixmap.as_mut());
    // The renderer produces premultiplied alpha; window icons want straight alpha.
    let rgba = pixmap
        .pixels()
        .iter()
        .flat_map(|pixel| {
            let color = pixel.demultiply();
            [color.red(), color.green(), color.blue(), color.alpha()]
        })
        .collect();
    Some(IconData { rgba, width: size, height: size })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn icon_is_rasterized() {
        let icon = window_icon().expect("the built-in icon is valid SVG");
        assert_eq!((icon.width, icon.height), (ICON_SIZE, ICON_SIZE));
        assert_eq!(icon.rgba.len(), (ICON_SIZE * ICON_SIZE * 4) as usize);
        let alpha_at = |x: u32, y: u32| icon.rgba[((y * ICON_SIZE + x) * 4 + 3) as usize];
        assert_eq!(alpha_at(0, 0), 0, "the corner outside the rounded tile is transparent");
        assert_eq!(alpha_at(ICON_SIZE / 2, ICON_SIZE / 2), 255, "the tile is opaque");
    }

    #[test]
    fn broken_svg_gives_no_icon() {
        assert!(rasterize(b"not svg", 16).is_none());
    }
}
