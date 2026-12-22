//! Themed screens on the renderer: measures a screen's texts and pictures with the real font and the real picture
//! files, and turns the interface core's drawing steps (`hyunasf-ui`) into interface draws. Reading the theme
//! files is [`crate::interface_theme`]'s job.

use std::cell::RefCell;
use std::collections::HashMap;
use std::sync::Arc;

use hyunasf_render::{DrawList, GpuContext, InterfaceCut, InterfaceDrawContent, InterfacePicture, InterfaceQuad, PixelRectangle, Renderer, TextDraw};
use hyunasf_ui::{ContentMeasurer, LayoutRectangle, PaintCommand, PaintContent};

use crate::interface_pictures::LoadedInterfacePicture;
use crate::resource_manager::ResourceManager;

/// Answers the interface core's questions with the renderer's font and the packs' pictures.
pub struct RendererContentMeasurer<'frame> {
    context: &'frame GpuContext,
    /// Measuring a text may add glyphs to the renderer's atlas.
    renderer: RefCell<&'frame mut Renderer>,
    resources: &'frame ResourceManager,
    /// Why pictures a theme names could not be read, one sentence per picture. A part sized by such a picture
    /// has no area and is never drawn, so this is the only place the mistake shows.
    unreadable_pictures: RefCell<Vec<String>>,
}

impl<'frame> RendererContentMeasurer<'frame> {
    pub fn new(context: &'frame GpuContext, renderer: &'frame mut Renderer, resources: &'frame ResourceManager) -> Self {
        Self { context, renderer: RefCell::new(renderer), resources, unreadable_pictures: RefCell::new(Vec::new()) }
    }

    /// The pictures that were asked for and could not be read, each once.
    pub fn into_unreadable_pictures(self) -> Vec<String> {
        self.unreadable_pictures.into_inner()
    }
}

impl ContentMeasurer for RendererContentMeasurer<'_> {
    fn text_size(&self, text: &str, size_pixels: f32) -> [f32; 2] {
        self.renderer.borrow_mut().measure_text(text, size_pixels)
    }

    fn picture_size(&self, path: &str) -> Option<[f32; 2]> {
        match self.resources.interface_picture(self.context, &self.renderer.borrow(), path) {
            Ok(picture) => Some(picture.size()),
            Err(error) => {
                let problem = format!("{error:#}");
                let mut unreadable_pictures = self.unreadable_pictures.borrow_mut();
                if !unreadable_pictures.contains(&problem) {
                    unreadable_pictures.push(problem);
                }
                None
            }
        }
    }
}

/// A drawing step with the picture it needs, if any, already loaded.
struct PreparedStep {
    command: PaintCommand,
    picture: Option<Arc<LoadedInterfacePicture>>,
}

/// One rectangle of what the program draws inside a part of a theme (style `content`): a picture or a plain color.
/// Its place is told from the part's top left corner, in the part's own units (pixels at interface scale 1), so
/// whoever draws it needs to know neither where the theme put the part nor the scale.
#[derive(Clone)]
pub struct EmbeddedPiece {
    /// `None` fills the rectangle with `color` alone.
    pub picture: Option<Arc<LoadedInterfacePicture>>,
    pub rectangle: PixelRectangle,
    /// The fill color, or what the picture is multiplied with.
    pub color: [f32; 4],
    /// Turns the piece around its middle, clockwise on screen.
    pub rotation_radians: f32,
}

impl EmbeddedPiece {
    /// Where the piece lies on the surface when its part is at `part` and the interface is drawn at `scale`.
    pub fn placed_inside(&self, part: PixelRectangle, scale: f32) -> PixelRectangle {
        PixelRectangle { left: part.left + self.rectangle.left * scale, top: part.top + self.rectangle.top * scale, right: part.left + self.rectangle.right * scale, bottom: part.top + self.rectangle.bottom * scale }
    }

    /// The piece as the interface pass draws it: placed inside `part` and cut to the part's outline, whose
    /// corners have `corner_radius` (surface pixels).
    fn quad_inside(&self, part: PixelRectangle, corner_radius: f32, scale: f32) -> InterfaceQuad<'_> {
        InterfaceQuad { picture: self.picture.as_deref().map(LoadedInterfacePicture::picture), rotation_radians: self.rotation_radians, cut: Some(InterfaceCut { rectangle: part, corner_radius }), ..InterfaceQuad::colored(self.placed_inside(part, scale), self.color) }
    }
}

/// What the program draws inside the parts of the themes, by the name the parts ask for it with.
pub type EmbeddedContents = HashMap<String, Vec<EmbeddedPiece>>;

/// The corner of a rectangle in which the first of the tiles laid over it lies.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TileOrigin {
    TopLeft,
    BottomLeft,
}

/// The top edges of the rows of tiles `tile_height` high that cover the span from `top` to `bottom`, the first row
/// at the end `origin` names. Nothing for tiles without a height.
pub fn tile_row_tops(top: f32, bottom: f32, tile_height: f32, origin: TileOrigin) -> Vec<f32> {
    if tile_height <= 0.0 || bottom <= top {
        return Vec::new();
    }
    let row_count = ((bottom - top) / tile_height).ceil() as usize;
    (0..row_count)
        .map(|row| match origin {
            TileOrigin::TopLeft => top + row as f32 * tile_height,
            TileOrigin::BottomLeft => bottom - (row + 1) as f32 * tile_height,
        })
        .collect()
}

/// Drawing steps ready to be added to a frame's draw list.
#[derive(Default)]
pub struct PreparedPaint {
    steps: Vec<PreparedStep>,
    scale: f32,
    /// Pictures a style names that could not be read.
    pub problems: Vec<String>,
}

fn pixel_rectangle(rectangle: LayoutRectangle) -> PixelRectangle {
    PixelRectangle::from_position_and_size([rectangle.left, rectangle.top], [rectangle.width, rectangle.height])
}

/// What `rectangle` and `clip` both cover (all of `rectangle` without a clip); empty when they do not meet.
pub fn common_area(rectangle: PixelRectangle, clip: Option<PixelRectangle>) -> PixelRectangle {
    let Some(clip) = clip else { return rectangle };
    let (left, top) = (rectangle.left.max(clip.left), rectangle.top.max(clip.top));
    PixelRectangle { left, top, right: rectangle.right.min(clip.right).max(left), bottom: rectangle.bottom.min(clip.bottom).max(top) }
}

impl PreparedPaint {
    /// Loads the pictures `commands` name. `scale` is the interface scale the commands were made for.
    pub fn new(commands: Vec<PaintCommand>, scale: f32, context: &GpuContext, renderer: &Renderer, resources: &ResourceManager) -> Self {
        let mut problems = Vec::new();
        let steps = commands
            .into_iter()
            .map(|command| {
                let picture = match &command.content {
                    PaintContent::Picture { path, .. } | PaintContent::PixelPicture { path, .. } | PaintContent::PictureTiledUpward { path, .. } => resources.interface_picture(context, renderer, path).map_err(|error| problems.push(format!("{error:#}"))).ok(),
                    _ => None,
                };
                PreparedStep { command, picture }
            })
            .collect();
        Self { steps, scale, problems }
    }

    /// Adds the steps to `draw_list`, over everything submitted before them. `embedded` is what the program draws
    /// inside the parts that ask for it by name (style `content`); a name nobody draws stays empty.
    pub fn draw<'paint>(&'paint self, draw_list: &mut DrawList<'paint>, embedded: &'paint EmbeddedContents) {
        for step in &self.steps {
            let rectangle = pixel_rectangle(step.command.rectangle);
            // What a list cuts its rows off at; a step with a cut of its own is cut at what both leave.
            let clip = step.command.clip.map(pixel_rectangle);
            match (&step.command.content, &step.picture) {
                (PaintContent::Fill { color, corner_radius, edge_softness }, _) => {
                    draw_list.draw_interface(InterfaceDrawContent::Quad(InterfaceQuad { corner_radius: *corner_radius, edge_softness: *edge_softness, ..InterfaceQuad::colored(rectangle, *color) }), clip);
                }
                (PaintContent::Gradient { upper_color, lower_color, corner_radius }, _) => {
                    draw_list.draw_interface(InterfaceDrawContent::Quad(InterfaceQuad { lower_color: Some(*lower_color), corner_radius: *corner_radius, ..InterfaceQuad::colored(rectangle, *upper_color) }), clip);
                }
                (PaintContent::Picture { tint, frame_insets, tiled, .. }, Some(picture)) => {
                    if *tiled {
                        self.draw_tiles_from(draw_list, rectangle, picture, *tint, TileOrigin::TopLeft, clip);
                    } else {
                        let framed = InterfacePicture { frame_insets: *frame_insets, frame_border_scale: self.scale, ..picture.picture() };
                        draw_list.draw_interface(InterfaceDrawContent::Quad(InterfaceQuad { picture: Some(framed), ..InterfaceQuad::colored(rectangle, *tint) }), clip);
                    }
                }
                (PaintContent::PixelPicture { tint, frame_insets, tiled, .. }, Some(picture)) => {
                    if *tiled {
                        self.draw_tiles_from(draw_list, rectangle, picture, *tint, TileOrigin::TopLeft, clip);
                    } else {
                        let framed = InterfacePicture { frame_insets: *frame_insets, frame_border_scale: self.scale, nearest: true, ..picture.picture() };
                        draw_list.draw_interface(InterfaceDrawContent::Quad(InterfaceQuad { picture: Some(framed), ..InterfaceQuad::colored(rectangle, *tint) }), clip);
                    }
                }
                (PaintContent::PictureTiledUpward { tint, .. }, Some(picture)) => self.draw_tiles_from(draw_list, rectangle, picture, *tint, TileOrigin::BottomLeft, clip),
                (PaintContent::Embedded { name, corner_radius }, _) => {
                    for piece in embedded.get(name).map(Vec::as_slice).unwrap_or_default() {
                        draw_list.draw_interface(InterfaceDrawContent::Quad(piece.quad_inside(rectangle, *corner_radius, self.scale)), Some(common_area(rectangle, clip)));
                    }
                }
                // A picture that could not be read is listed among the problems and left out.
                (PaintContent::PictureTiledUpward { .. }, None) => {}
                (PaintContent::Picture { .. }, None) => {}
                (PaintContent::PixelPicture { .. }, None) => {}
                (PaintContent::Text { text, size_pixels, color }, _) => {
                    draw_list.draw_interface(InterfaceDrawContent::Text(TextDraw::new(text.clone(), [rectangle.left, rectangle.top], *size_pixels).with_color(*color)), clip);
                }
            }
        }
    }

    /// Repeats `picture` at its own (scaled) size over `rectangle`, the first tile in the corner `origin` names;
    /// the tiles that reach over the edges across from that corner are cut off there, and all of them at `clip`.
    fn draw_tiles_from<'paint>(&'paint self, draw_list: &mut DrawList<'paint>, rectangle: PixelRectangle, picture: &'paint LoadedInterfacePicture, tint: [f32; 4], origin: TileOrigin, clip: Option<PixelRectangle>) {
        let [tile_width, tile_height] = picture.size().map(|side| side * self.scale);
        if tile_width <= 0.0 || tile_height <= 0.0 {
            return;
        }
        for top in tile_row_tops(rectangle.top, rectangle.bottom, tile_height, origin) {
            let mut left = rectangle.left;
            while left < rectangle.right {
                let tile = PixelRectangle::from_position_and_size([left, top], [tile_width, tile_height]);
                draw_list.draw_interface(InterfaceDrawContent::Quad(InterfaceQuad { picture: Some(picture.picture()), ..InterfaceQuad::colored(tile, tint) }), Some(common_area(rectangle, clip)));
                left += tile_width;
            }
        }
    }
}

#[cfg(test)]
#[path = "../../../../tests/unit/client/app/interface_view.rs"]
mod tests;
