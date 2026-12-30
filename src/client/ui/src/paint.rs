//! What to draw for a laid out screen: the look properties of the computed styles turned into a list of plain
//! drawing steps, back to front. Pure; the client maps the steps onto its renderer and its picture files.
//!
//! | Property | Values | Meaning |
//! |---|---|---|
//! | `shadow` | color, blur, optionally x and y offset | a soft blot of that color behind the part |
//! | `background` | 1 or 2 colors | fills the part's rectangle; of two colors the first is at the upper edge and turns into the second towards the lower one |
//! | `border-color` | 1, 2 or 4 colors (all; top-bottom left-right; top right bottom left) | lines along the inside of the part's edges (square corners) |
//! | `border-width` | 1, 2 or 4 lengths, like `margin` (1 without) | how thick those lines are |
//! | `radius` | length | rounds the corners of the background and the shadow |
//! | `frame-corners` | 4 picture paths or `none` (top left, top right, bottom right, bottom left) | drawn in the corners at their own size |
//! | `frame-edges` | 4 picture paths or `none` (top, right, bottom, left) | repeated along the edges, between the corners |
//! | `frame-fill` | picture path or color | repeated (a color: filled) over what the corners and edges leave free |
//! | `image` | picture path | the picture, stretched over the part's rectangle (above background and frame) |
//! | `image-fit` | `stretch` (default), `cover`, `tile`, `tile-up` | `cover` fills the part with the picture in its own proportions, centered; what does not fit is cut off (a background for every window size); `tile` repeats the picture at its own size instead of stretching it, from the part's top left corner; `tile-up` does so from its bottom left corner upwards (a gauge that fills from below keeps the lower end of its picture) |
//! | `frame` | 4 numbers (left top right bottom, in the picture's pixels) | `image` is a frame of nine parts: its borders keep their size, its middle stretches |
//! | `content` | a name (`mini-map`) | the program draws the named live picture inside the part, over its background and picture and cut to its outline (`radius` rounds it; half the side makes a circle). The part's place and size stay the theme's. What names exist is the program's business |
//! | `fill-axis` | `horizontal` (default), `vertical` | along which side a part shrinks that the logic says is not full (a gauge; [`crate::view::ScreenView::set_filled_share`]) |
//! | `color` | color | multiplied with the picture |
//! | `opacity` | 0..1 | fades everything the part itself draws |
//! | `text-color` | color | color of a text part's letters (white without it) |
//! | `font-size` | length | height of a text part's letters |
//! | `text-wrap`, `line-height` | see `layout.rs` | the lines of a text that is broken into lines |
//! | `text-align` | `start` `center` `end`, once (across) or twice (across, down) | where the text sits inside the part, within its `padding` |
//! | `cell-background` | color | fills every cell of a `slots` grid |
//! | `cell-border-color` | color | outlines every cell of a `slots` grid |
//! | `cell-border-width` | length | width of those outlines (1 without) |
//! | `cell-radius` | length | rounds the corners of cells in a `slots` grid |
//! | `cell-highlight` | color | laid over the cell of a slot part the pointer is on |
//! | `item-mark` | color or picture path | laid over every marked item of a slot part |
//! | `cell-lock` | color or picture | laid over every cell of a slot part that takes no items right now |
//! | `item-dim` | color | laid over every dimmed item of a slot part |
//! | `item-rest` | color | laid over the share of a resting item of a slot part that still has to pass |
//! | `item-filter` | `linear` (default), `nearest` | how item pictures are sampled when they are scaled |
//! | `item-fit` | `natural` (default), `cells` | whether item pictures keep their proportions or fill their occupied cells |
//! | `caret-color` | color | the line that shows where typing goes in an `input` part (without it: `text-color`) |
//!
//! A slot part draws the items lying in it over its own look: each item's picture over its cells, its count in
//! the bottom right corner in the slot part's `font-size` and `text-color`.
//!
//! A `tooltip` part is not drawn in place: [`tooltip_commands`] draws it at the pointer, `left` / `top` away
//! from it, as large as its text and `padding`.

use std::ops::Range;

use crate::kinds;
use crate::layout::{ContentMeasurer, DEFAULT_FONT_SIZE, LayoutRectangle};
use crate::slots::{SlotGrid, SlotGridStyle, SlotItem, TooltipLine};
use crate::structure::{ElementId, Structure};
use crate::style::ComputedStyle;
use crate::text_wrap::{self, WrappedText};
use crate::value::Value;
use crate::view::InputRule;

/// What stands for every character of a secret input.
const SECRET_CHARACTER: &str = "*";

const WHITE: [f32; 4] = [1.0; 4];
/// How much of an item stays visible in its cell while the user carries it at the pointer.
const CARRIED_ITEM_OPACITY: f32 = 0.4;
/// Distance of a tooltip from the pointer when its style gives none, at interface scale 1.
const DEFAULT_TOOLTIP_OFFSET: [f32; 2] = [0.0, 20.0];
/// Height of an empty tooltip line when the tooltip's style has no `gap`, at interface scale 1.
const DEFAULT_TOOLTIP_GAP: f32 = 5.0;
/// The layout rounds a part to whole pixels after its text was broken into lines; a line may be this much wider than the
/// part by then without being broken anew.
const LAYOUT_ROUNDING: f32 = 1.0;

#[derive(Debug, Clone, PartialEq)]
pub enum PaintContent {
    /// A plain rectangle.
    Fill {
        color: [f32; 4],
        corner_radius: f32,
        /// Width of the fade across the edge in pixels; zero for a crisp edge.
        edge_softness: f32,
    },
    /// A plain rectangle whose color goes from `upper_color` at its upper edge to `lower_color` at its lower one.
    Gradient { upper_color: [f32; 4], lower_color: [f32; 4], corner_radius: f32 },
    /// A picture stretched over the rectangle.
    Picture {
        path: String,
        /// Multiplied with the picture's colors.
        tint: [f32; 4],
        /// Border widths (left, top, right, bottom) in the picture's pixels when it is a frame of nine parts.
        frame_insets: Option<[f32; 4]>,
        /// Repeated at its own size from the rectangle's top left corner instead of stretched.
        tiled: bool,
    },
    /// A picture repeated at its own size from the rectangle's bottom left corner, upwards and to the right; what
    /// reaches over the top and right edges is cut off there.
    PictureTiledUpward { path: String, tint: [f32; 4] },
    /// What the program draws by itself inside the rectangle, cut to it with corners of `corner_radius` (style
    /// `content`): this layer only says where it belongs among the other steps.
    Embedded { name: String, corner_radius: f32 },
    /// A picture sampled without smoothing, used for pixel icons that are enlarged by a theme.
    PixelPicture { path: String, tint: [f32; 4], frame_insets: Option<[f32; 4]>, tiled: bool },
    /// A text whose top left corner is the rectangle's.
    Text { text: String, size_pixels: f32, color: [f32; 4] },
}

/// One drawing step.
#[derive(Debug, Clone, PartialEq)]
pub struct PaintCommand {
    /// The part this step belongs to.
    pub element: ElementId,
    /// In physical pixels.
    pub rectangle: LayoutRectangle,
    pub content: PaintContent,
    /// The box the step is cut off at (the parts of a list's rows are cut off at their list); `None` for a step
    /// that is drawn whole.
    pub clip: Option<LayoutRectangle>,
}

/// A cell of a slot part.
pub type SlotCell = (ElementId, usize);

/// A laid out screen and what it shows. The slices are by [`ElementId::index`].
#[derive(Debug, Clone, Copy)]
pub struct PaintInput<'screen> {
    pub structure: &'screen Structure,
    pub styles: &'screen [ComputedStyle],
    pub rectangles: &'screen [LayoutRectangle],
    /// See [`crate::layout::hidden_elements`].
    pub hidden: &'screen [bool],
    pub texts: &'screen [Option<String>],
    /// What each `input` part takes; the text of a secret one is drawn as stars.
    pub input_rules: &'screen [InputRule],
    /// The color a list row gave a part's text; a part without one has the color of its style.
    pub text_colors: &'screen [Option<[f32; 4]>],
    pub slot_items: &'screen [Vec<SlotItem>],
    /// The cell each slot part shows in its top left corner; a part shows the cells from there on.
    pub first_shown_cells: &'screen [usize],
    /// How many cells of each slot part take items; `None` for all.
    pub usable_cell_counts: &'screen [Option<usize>],
    /// The box each part is cut off at, if any (see [`PaintCommand::clip`]).
    pub clips: &'screen [Option<LayoutRectangle>],
    /// The cell under the pointer.
    pub hovered_cell: Option<SlotCell>,
    /// The cell whose item the user carries at the pointer.
    pub carried_cell: Option<SlotCell>,
    /// The `input` part that shows the caret right now, and the character the caret stands before.
    pub caret: Option<(ElementId, usize)>,
    pub scale: f32,
}

fn faded(color: [f32; 4], opacity: f32) -> [f32; 4] {
    [color[0], color[1], color[2], color[3] * opacity]
}

fn has_area(rectangle: LayoutRectangle) -> bool {
    rectangle.width > 0.0 && rectangle.height > 0.0
}

/// The smallest rectangle in the proportions of a picture of `picture_size` that covers `area`, on the same middle; `area`
/// itself for a picture without a size.
fn covering_rectangle(area: LayoutRectangle, [picture_width, picture_height]: [f32; 2]) -> LayoutRectangle {
    if picture_width <= 0.0 || picture_height <= 0.0 {
        return area;
    }
    let factor = (area.width / picture_width).max(area.height / picture_height);
    let (width, height) = (picture_width * factor, picture_height * factor);
    LayoutRectangle { left: area.left + (area.width - width) * 0.5, top: area.top + (area.height - height) * 0.5, width, height }
}

/// What both rectangles cover; without area when they do not meet.
fn common_area(first: LayoutRectangle, second: LayoutRectangle) -> LayoutRectangle {
    let (left, top) = (first.left.max(second.left), first.top.max(second.top));
    let (right, bottom) = ((first.left + first.width).min(second.left + second.width), (first.top + first.height).min(second.top + second.height));
    LayoutRectangle { left, top, width: (right - left).max(0.0), height: (bottom - top).max(0.0) }
}

/// How far along the free room a text starts: 0 at the start, 1 at the end.
fn alignment_share(value: Option<&Value>) -> f32 {
    match value.and_then(Value::as_keyword) {
        Some("center") => 0.5,
        Some("end") => 1.0,
        _ => 0.0,
    }
}

/// The picture paths of a four valued frame property; `none` (or anything that is no path) leaves a place empty.
fn frame_paths<'style>(style: &'style ComputedStyle, property: &str) -> [Option<&'style str>; 4] {
    let values = style.values(property);
    std::array::from_fn(|index| values.get(index).and_then(Value::as_text))
}

struct Painter<'screen, 'measurer> {
    input: &'screen PaintInput<'screen>,
    content_measurer: &'measurer dyn ContentMeasurer,
    commands: Vec<PaintCommand>,
}

impl Painter<'_, '_> {
    fn push(&mut self, element: ElementId, rectangle: LayoutRectangle, content: PaintContent) {
        self.commands.push(PaintCommand { element, rectangle, content, clip: None });
    }

    /// Size of the picture at `path` on the surface; nothing for a missing picture.
    fn picture_size(&self, path: &str) -> [f32; 2] {
        self.content_measurer.picture_size(path).map_or([0.0, 0.0], |size| size.map(|side| side * self.input.scale))
    }

    fn font_size(&self, style: &ComputedStyle) -> f32 {
        style.number("font-size").unwrap_or(DEFAULT_FONT_SIZE) * self.input.scale
    }

    /// Everything the part at `index` draws by itself when it is at `rectangle` and shows `text`.
    fn paint_element(&mut self, index: usize, rectangle: LayoutRectangle, text: Option<&str>) {
        let Some(style) = self.input.styles.get(index) else { return };
        let (element, scale) = (ElementId(index), self.input.scale);
        let opacity = style.number("opacity").unwrap_or(1.0).clamp(0.0, 1.0);
        let corner_radius = style.number("radius").unwrap_or(0.0) * scale;
        if has_area(rectangle) {
            if let [Value::Color(color), rest @ ..] = style.values("shadow") {
                let length = |position: usize| rest.get(position).and_then(Value::as_number).unwrap_or(0.0) * scale;
                let shifted = LayoutRectangle { left: rectangle.left + length(1), top: rectangle.top + length(2), ..rectangle };
                self.push(element, shifted, PaintContent::Fill { color: faded(*color, opacity), corner_radius, edge_softness: length(0) });
            }
            match style.values("background") {
                [Value::Color(upper), Value::Color(lower)] => self.push(element, rectangle, PaintContent::Gradient { upper_color: faded(*upper, opacity), lower_color: faded(*lower, opacity), corner_radius }),
                _ => {
                    if let Some(color) = style.color("background") {
                        self.push(element, rectangle, PaintContent::Fill { color: faded(color, opacity), corner_radius, edge_softness: 0.0 });
                    }
                }
            }
            self.paint_border(element, style, rectangle, opacity);
            let tint = faded(style.color("color").unwrap_or(WHITE), opacity);
            self.paint_frame(element, style, rectangle, tint, opacity);
            if let Some(path) = style.text("image") {
                let frame_insets = match style.values("frame") {
                    [Value::Number(left), Value::Number(top), Value::Number(right), Value::Number(bottom)] => Some([*left, *top, *right, *bottom]),
                    _ => None,
                };
                match style.keyword("image-fit") {
                    Some("tile-up") => self.push(element, rectangle, PaintContent::PictureTiledUpward { path: path.to_owned(), tint }),
                    Some("cover") => {
                        let content = PaintContent::Picture { path: path.to_owned(), tint, frame_insets: None, tiled: false };
                        self.commands.push(PaintCommand { element, rectangle: covering_rectangle(rectangle, self.picture_size(path)), content, clip: Some(rectangle) });
                    }
                    fit => self.push(element, rectangle, PaintContent::Picture { path: path.to_owned(), tint, frame_insets, tiled: fit == Some("tile") }),
                }
            }
            if let Some(name) = style.keyword("content") {
                self.push(element, rectangle, PaintContent::Embedded { name: name.to_owned(), corner_radius });
            }
            if kinds::holds_items(&self.input.structure.element(element).kind) {
                if self.input.structure.element(element).kind == kinds::SLOTS {
                    self.paint_slot_cells(element, style, rectangle, opacity);
                }
                self.paint_items(element, style, rectangle, opacity);
            }
        }
        if let Some(text) = text.filter(|text| !text.is_empty()) {
            self.paint_text(element, style, rectangle, text, opacity);
        }
        if let Some((_, caret)) = self.input.caret.filter(|(input, _)| *input == element) {
            self.paint_caret(element, style, rectangle, text.unwrap_or_default(), caret, opacity);
        }
    }

    /// The lines along the inside of the part's edges; the top and bottom lines take the corners.
    fn paint_border(&mut self, element: ElementId, style: &ComputedStyle, rectangle: LayoutRectangle, opacity: f32) {
        let [top_color, right_color, bottom_color, left_color] = style.sides("border-color").map(|side| side.and_then(Value::as_color));
        if [top_color, right_color, bottom_color, left_color].iter().all(Option::is_none) {
            return;
        }
        let widths = if style.values("border-width").is_empty() { [1.0; 4] } else { style.side_lengths("border-width") };
        let [top_width, right_width, bottom_width, left_width] = widths.map(|width| (width * self.input.scale).min(rectangle.width).min(rectangle.height));
        let (inner_top, inner_height) = (rectangle.top + top_width, (rectangle.height - top_width - bottom_width).max(0.0));
        let lines = [
            (top_color, LayoutRectangle { height: top_width, ..rectangle }),
            (bottom_color, LayoutRectangle { top: rectangle.top + rectangle.height - bottom_width, height: bottom_width, ..rectangle }),
            (left_color, LayoutRectangle { top: inner_top, width: left_width, height: inner_height, ..rectangle }),
            (right_color, LayoutRectangle { left: rectangle.left + rectangle.width - right_width, top: inner_top, width: right_width, height: inner_height }),
        ];
        for (color, line) in lines {
            if let Some(color) = color.filter(|_| has_area(line)) {
                self.push(element, line, PaintContent::Fill { color: faded(color, opacity), corner_radius: 0.0, edge_softness: 0.0 });
            }
        }
    }

    /// The frame made of separate pictures: corners at their own size, edges repeated between them, the fill
    /// repeated over the rest (how the old client builds its boards and bars).
    fn paint_frame(&mut self, element: ElementId, style: &ComputedStyle, rectangle: LayoutRectangle, tint: [f32; 4], opacity: f32) {
        let [top_left, top_right, bottom_right, bottom_left] = frame_paths(style, "frame-corners");
        let [top, right, bottom, left] = frame_paths(style, "frame-edges");
        let (fill, fill_color) = (style.text("frame-fill"), style.color("frame-fill"));
        if [top_left, top_right, bottom_right, bottom_left, top, right, bottom, left, fill].iter().all(Option::is_none) && fill_color.is_none() {
            return;
        }
        let size = |path: Option<&str>| path.map_or([0.0, 0.0], |path| self.picture_size(path));
        let (top_left_size, top_right_size, bottom_right_size, bottom_left_size) = (size(top_left), size(top_right), size(bottom_right), size(bottom_left));
        let (top_thickness, right_thickness, bottom_thickness, left_thickness) = (size(top)[1], size(right)[0], size(bottom)[1], size(left)[0]);
        let (rectangle_right, rectangle_bottom) = (rectangle.left + rectangle.width, rectangle.top + rectangle.height);
        let tiled = |painter: &mut Self, path: Option<&str>, left: f32, top: f32, right: f32, bottom: f32| {
            let area = LayoutRectangle { left, top, width: right - left, height: bottom - top };
            if let Some(path) = path.filter(|_| has_area(area)) {
                painter.push(element, area, PaintContent::Picture { path: path.to_owned(), tint, frame_insets: None, tiled: true });
            }
        };
        // What an edge leaves free on its side: its own thickness, or without an edge that of the corners there.
        let free = |thickness: f32, has_edge: bool, first_corner: f32, second_corner: f32| if has_edge { thickness } else { first_corner.max(second_corner) };
        let fill_left = rectangle.left + free(left_thickness, left.is_some(), top_left_size[0], bottom_left_size[0]);
        let fill_right = rectangle_right - free(right_thickness, right.is_some(), top_right_size[0], bottom_right_size[0]);
        let fill_top = rectangle.top + free(top_thickness, top.is_some(), top_left_size[1], top_right_size[1]);
        let fill_bottom = rectangle_bottom - free(bottom_thickness, bottom.is_some(), bottom_left_size[1], bottom_right_size[1]);
        tiled(self, fill, fill_left, fill_top, fill_right, fill_bottom);
        let fill_area = LayoutRectangle { left: fill_left, top: fill_top, width: fill_right - fill_left, height: fill_bottom - fill_top };
        if let Some(color) = fill_color.filter(|_| has_area(fill_area)) {
            self.push(element, fill_area, PaintContent::Fill { color: faded(color, opacity), corner_radius: 0.0, edge_softness: 0.0 });
        }
        tiled(self, top, rectangle.left + top_left_size[0], rectangle.top, rectangle_right - top_right_size[0], rectangle.top + top_thickness);
        tiled(self, bottom, rectangle.left + bottom_left_size[0], rectangle_bottom - bottom_thickness, rectangle_right - bottom_right_size[0], rectangle_bottom);
        tiled(self, left, rectangle.left, rectangle.top + top_left_size[1], rectangle.left + left_thickness, rectangle_bottom - bottom_left_size[1]);
        tiled(self, right, rectangle_right - right_thickness, rectangle.top + top_right_size[1], rectangle_right, rectangle_bottom - bottom_right_size[1]);
        let corners = [
            (top_left, top_left_size, rectangle.left, rectangle.top),
            (top_right, top_right_size, rectangle_right - top_right_size[0], rectangle.top),
            (bottom_right, bottom_right_size, rectangle_right - bottom_right_size[0], rectangle_bottom - bottom_right_size[1]),
            (bottom_left, bottom_left_size, rectangle.left, rectangle_bottom - bottom_left_size[1]),
        ];
        for (path, [width, height], left, top) in corners {
            if let Some(path) = path.filter(|_| width > 0.0 && height > 0.0) {
                self.push(element, LayoutRectangle { left, top, width, height }, PaintContent::Picture { path: path.to_owned(), tint, frame_insets: None, tiled: false });
            }
        }
    }

    /// The items lying in a slot part, and the highlight of the cell under the pointer.
    fn paint_items(&mut self, element: ElementId, style: &ComputedStyle, rectangle: LayoutRectangle, opacity: f32) {
        let grid_style = SlotGridStyle::from_style(style);
        let grid = grid_style.resolve(rectangle, self.input.scale);
        let items = self.input.slot_items.get(element.index()).map_or(&[][..], Vec::as_slice);
        let carried_cell = self.input.carried_cell.filter(|(slots, _)| *slots == element).map(|(_, cell)| cell);
        // Where a cell is on the open page; `None` for the cells of the other pages.
        let first_shown_cell = self.input.first_shown_cells.get(element.index()).copied().unwrap_or(0);
        let item_rectangle_of = |cell: usize, height_cells: u32| grid.item_rectangle(cell.checked_sub(first_shown_cell)?, height_cells);
        for item in items {
            let Some(cell_rectangle) = item_rectangle_of(item.cell, 1) else { continue };
            // Keep the source icon's aspect ratio for every grid. In particular, cell-size must not
            // change legacy item artwork (the classic theme matches the original client pixel for pixel).
            let item_rectangle = if style.keyword("item-fit") == Some("cells") {
                item_rectangle_of(item.cell, item.height_cells).unwrap_or(cell_rectangle)
            } else {
                match self.content_measurer.picture_size(&item.icon) {
                    Some([picture_width, picture_height]) if picture_width > 0.0 => LayoutRectangle { height: cell_rectangle.width * picture_height / picture_width, ..cell_rectangle },
                    _ => cell_rectangle,
                }
            };
            let item_opacity = if carried_cell == Some(item.cell) { opacity * CARRIED_ITEM_OPACITY } else { opacity };
            let icon = if style.keyword("item-filter") == Some("nearest") {
                PaintContent::PixelPicture { path: item.icon.clone(), tint: faded(WHITE, item_opacity), frame_insets: None, tiled: false }
            } else {
                PaintContent::Picture { path: item.icon.clone(), tint: faded(WHITE, item_opacity), frame_insets: None, tiled: false }
            };
            self.push(element, item_rectangle, icon);
            if item.is_marked {
                match style.values("item-mark").first() {
                    Some(Value::Color(color)) => self.push(element, item_rectangle, PaintContent::Fill { color: faded(*color, item_opacity), corner_radius: 0.0, edge_softness: 0.0 }),
                    Some(mark) => {
                        if let Some(path) = mark.as_text() {
                            self.push(element, cell_rectangle, PaintContent::Picture { path: path.to_owned(), tint: faded(WHITE, item_opacity), frame_insets: None, tiled: false });
                        }
                    }
                    None => {}
                }
            }
            if let (true, Some(color)) = (item.is_dimmed, style.color("item-dim")) {
                self.push(element, item_rectangle, PaintContent::Fill { color: faded(color, item_opacity), corner_radius: 0.0, edge_softness: 0.0 });
            }
            if let (true, Some(color)) = (item.rest_share > 0.0, style.color("item-rest")) {
                // The cover shrinks towards the item's top edge as the rest passes.
                let resting = LayoutRectangle { height: (item_rectangle.height * item.rest_share.min(1.0)).round(), ..item_rectangle };
                self.push(element, resting, PaintContent::Fill { color: faded(color, item_opacity), corner_radius: 0.0, edge_softness: 0.0 });
            }
            if let Some(count_text) = item.count_text.as_deref().filter(|count_text| !count_text.is_empty()) {
                let size_pixels = self.font_size(style);
                let [width, height] = self.content_measurer.text_size(count_text, size_pixels);
                let corner = LayoutRectangle { left: (item_rectangle.left + item_rectangle.width - width).round(), top: (item_rectangle.top + item_rectangle.height - height).round(), width, height };
                self.push(element, corner, PaintContent::Text { text: count_text.to_owned(), size_pixels, color: faded(style.color("text-color").unwrap_or(WHITE), item_opacity) });
            }
        }
        self.paint_locked_cells(element, style, &grid, opacity);
        if let (Some(color), Some((_, cell))) = (style.color("cell-highlight"), self.input.hovered_cell.filter(|(slots, _)| *slots == element)) {
            // A high item is highlighted as a whole, as far as the slot part reaches.
            let highlighted = grid_style.item_covering(items, cell).map_or_else(|| item_rectangle_of(cell, 1), |item| item_rectangle_of(item.cell, item.height_cells));
            if let Some(highlighted) = highlighted.map(|highlighted| LayoutRectangle { height: highlighted.height.min(rectangle.top + rectangle.height - highlighted.top), ..highlighted }) {
                self.push(element, highlighted, PaintContent::Fill { color: faded(color, opacity), corner_radius: 0.0, edge_softness: 0.0 });
            }
        }
    }

    /// Covers the cells that take no items right now ([`super::view::ScreenView::set_usable_cell_count`]).
    fn paint_locked_cells(&mut self, element: ElementId, style: &ComputedStyle, grid: &SlotGrid, opacity: f32) {
        let (Some(usable_cell_count), Some(lock)) = (self.input.usable_cell_counts.get(element.index()).copied().flatten(), style.values("cell-lock").first()) else { return };
        for cell_rectangle in (usable_cell_count..grid.cell_count()).filter_map(|cell| grid.cell_rectangle(cell)) {
            let cover = match (lock, lock.as_text()) {
                (Value::Color(color), _) => PaintContent::Fill { color: faded(*color, opacity), corner_radius: 0.0, edge_softness: 0.0 },
                (_, Some(path)) => PaintContent::Picture { path: path.to_owned(), tint: faded(WHITE, opacity), frame_insets: None, tiled: false },
                _ => return,
            };
            self.push(element, cell_rectangle, cover);
        }
    }

    /// Draws the individual surfaces of a slot grid. A theme can give a `slots` part modern cell styling without
    /// relying on a tiled legacy slot image.
    fn paint_slot_cells(&mut self, element: ElementId, style: &ComputedStyle, rectangle: LayoutRectangle, opacity: f32) {
        let Some(background) = style.color("cell-background") else { return };
        let grid_style = SlotGridStyle::from_style(style);
        let grid = grid_style.resolve(rectangle, self.input.scale);
        let radius = style.number("cell-radius").unwrap_or(0.0) * self.input.scale;
        let border = style.color("cell-border-color").map(|color| faded(color, opacity));
        let border_width = (style.number("cell-border-width").unwrap_or(1.0) * self.input.scale).max(0.0);
        for cell in 0..grid.cell_count() {
            let Some(cell_rectangle) = grid.cell_rectangle(cell) else { continue };
            self.push(element, cell_rectangle, PaintContent::Fill { color: faded(background, opacity), corner_radius: radius, edge_softness: 0.0 });
            let Some(border) = border.filter(|_| border_width > 0.0) else { continue };
            let width = border_width.min(cell_rectangle.width / 2.0).min(cell_rectangle.height / 2.0);
            let (left, top, right, bottom) = (cell_rectangle.left, cell_rectangle.top, cell_rectangle.left + cell_rectangle.width, cell_rectangle.top + cell_rectangle.height);
            let edges = [
                LayoutRectangle { left, top, width: cell_rectangle.width, height: width },
                LayoutRectangle { left, top: bottom - width, width: cell_rectangle.width, height: width },
                LayoutRectangle { left, top: top + width, width, height: (cell_rectangle.height - 2.0 * width).max(0.0) },
                LayoutRectangle { left: right - width, top: top + width, width, height: (cell_rectangle.height - 2.0 * width).max(0.0) },
            ];
            for edge in edges {
                self.push(element, edge, PaintContent::Fill { color: border, corner_radius: 0.0, edge_softness: 0.0 });
            }
        }
    }

    /// The part's text, placed inside its rectangle (less the padding) by `text-align`, line by line when it is wrapped.
    /// A text may reach beyond a rectangle that is smaller than it: centered on a rectangle without width it is centered
    /// on a point.
    fn paint_text(&mut self, element: ElementId, style: &ComputedStyle, rectangle: LayoutRectangle, text: &str, opacity: f32) {
        let size_pixels = self.font_size(style);
        let color = faded(self.input.text_colors.get(element.index()).copied().flatten().or(style.color("text-color")).unwrap_or(WHITE), opacity);
        for (line, place) in self.text_lines(style, rectangle, text) {
            self.push(element, place, PaintContent::Text { text: text[line].to_owned(), size_pixels, color });
        }
    }

    /// The caret of an `input` part: a thin line as high as the letters, before the `caret`th character of
    /// `text`.
    fn paint_caret(&mut self, element: ElementId, style: &ComputedStyle, rectangle: LayoutRectangle, text: &str, caret: usize, opacity: f32) {
        let size_pixels = self.font_size(style);
        let caret_byte = text.char_indices().nth(caret).map_or(text.len(), |(position, _)| position);
        // The caret stands on the last line that begins at or before it: behind a break it is at the start of the new line.
        let Some((line, place)) = self.text_lines(style, rectangle, text).into_iter().rfind(|(line, _)| line.start <= caret_byte) else { return };
        // The blank at a break belongs to no line; before and behind it the caret stands at the end of the line.
        let text_before = &text[line.start..caret_byte.min(line.end)];
        let width_before = if text_before.is_empty() { 0.0 } else { self.content_measurer.text_size(text_before, size_pixels)[0] };
        let caret_line = LayoutRectangle { left: (place.left + width_before).round(), top: place.top, width: self.input.scale.max(1.0).round(), height: size_pixels };
        let color = style.color("caret-color").or(style.color("text-color")).unwrap_or(WHITE);
        self.push(element, caret_line, PaintContent::Fill { color: faded(color, opacity), corner_radius: 0.0, edge_softness: 0.0 });
    }

    /// The lines of `text` (byte ranges of it) and where each stands in a part at `rectangle`; see [`Self::paint_text`].
    /// There is always at least one, for the caret of an empty input.
    fn text_lines(&self, style: &ComputedStyle, rectangle: LayoutRectangle, text: &str) -> Vec<(Range<usize>, LayoutRectangle)> {
        let size_pixels = self.font_size(style);
        let [padding_top, padding_right, padding_bottom, padding_left] = style.side_lengths("padding").map(|side| side * self.input.scale);
        let (across, down) = match style.values("text-align") {
            [across, down, ..] => (alignment_share(Some(across)), alignment_share(Some(down))),
            [across] => (alignment_share(Some(across)), 0.0),
            _ => (0.0, 0.0),
        };
        let (left, top) = (rectangle.left + padding_left, rectangle.top + padding_top);
        let (free_width, free_height) = (rectangle.width - padding_left - padding_right, rectangle.height - padding_top - padding_bottom);
        let Some(line_height) = text_wrap::wrapping_line_height(style, self.input.scale) else {
            let mut place = LayoutRectangle { left: left.round(), top: top.round(), width: rectangle.width, height: rectangle.height };
            if across > 0.0 || down > 0.0 {
                let [width, height] = self.content_measurer.text_size(text, size_pixels);
                place = LayoutRectangle { left: (left + (free_width - width) * across).round(), top: (top + (free_height - height) * down).round(), width, height };
            }
            return vec![(0..text.len(), place)];
        };
        let wrapped = WrappedText::new(text, free_width + LAYOUT_ROUNDING, size_pixels, line_height, self.content_measurer);
        let top = top + (free_height - wrapped.size()[1]) * down;
        let place_of = |(number, (_, width)): (usize, &(Range<usize>, f32))| LayoutRectangle { left: (left + (free_width - width) * across).round(), top: (top + number as f32 * wrapped.line_height).round(), width: *width, height: wrapped.line_height };
        wrapped.lines.iter().enumerate().map(|line| (line.1.0.clone(), place_of(line))).collect()
    }
}

/// The drawing steps of a screen, back to front: every part after its parent, in the order of the structure file,
/// and within a part its shadow, background, frame, picture, items and text. Hidden parts and tooltips draw
/// nothing here; parts without area draw nothing but their text.
pub fn paint_commands(input: &PaintInput<'_>, content_measurer: &dyn ContentMeasurer) -> Vec<PaintCommand> {
    let mut painter = Painter { input, content_measurer, commands: Vec::new() };
    for (index, element) in input.structure.elements().iter().enumerate() {
        let Some(rectangle) = input.rectangles.get(index).copied() else { continue };
        if input.hidden.get(index).copied().unwrap_or(false) || element.kind == kinds::TOOLTIP {
            continue;
        }
        let clip = input.clips.get(index).copied().flatten();
        // A row that is scrolled out of its list altogether is not drawn at all.
        if clip.is_some_and(|clip| rectangle.top >= clip.top + clip.height || rectangle.top + rectangle.height <= clip.top) {
            continue;
        }
        let text = input.texts.get(index).and_then(|text| text.as_deref()).filter(|_| kinds::shows_text(&element.kind) || kinds::takes_text(&element.kind));
        let stars = text.filter(|_| input.input_rules.get(index).is_some_and(|rule| rule.is_secret)).map(|text| SECRET_CHARACTER.repeat(text.chars().count()));
        let first_command = painter.commands.len();
        painter.paint_element(index, rectangle, stars.as_deref().or(text));
        for command in &mut painter.commands[first_command..] {
            command.clip = match (command.clip, clip) {
                (Some(own), Some(list)) => Some(common_area(own, list)),
                (own, list) => own.or(list),
            };
        }
    }
    painter.commands
}

/// One text of a tooltip row, measured.
struct TooltipText<'line> {
    text: &'line str,
    size_pixels: f32,
    color: [f32; 4],
    width: f32,
}

/// One row of a tooltip, measured: a line, or an entry with its pictures and the lines under its headline.
/// Places are relative to the row's top left corner, in physical pixels.
#[derive(Default)]
struct TooltipRow<'line> {
    /// Under each other, `pitch` apart.
    texts: Vec<TooltipText<'line>>,
    pitch: f32,
    /// Room around the texts (top, right, bottom, left).
    padding: [f32; 4],
    /// Where the texts stand across the room the row has: 0 at the start, 1 at the end.
    across: f32,
    pictures: Vec<(String, LayoutRectangle)>,
    width: f32,
    height: f32,
}

/// The drawing steps of the tooltip part `tooltip` showing `lines` for a pointer at `pointer`: as large as its
/// lines and its padding (and at least `min-width` wide), `left` / `top` away from the pointer, moved back inside
/// a surface of `viewport_size` where it would leave it.
///
/// The lines stand under each other, `line-height` apart (without it: as high as their letters), each placed
/// across by the tooltip's `text-align`; an empty line is a gap as high as the tooltip's `gap`. A line with a
/// class takes font size and color from the tooltip's `text` child with that class.
///
/// An entry ([`crate::slots::TooltipEntry`]) is one row laid out by the style of its class: its texts (the headline,
/// then its details, each in the color of its own class) stand `line-height` apart inside the row's `padding`,
/// placed across by its `text-align`; the row is at least `height` high. The style's `image` is drawn at its own
/// size, `left` / `top` away from the row's corner (a socket's frame), and the entry's picture centered on it
/// (without an `image`: at that place).
pub fn tooltip_commands<'lines>(input: &PaintInput<'_>, tooltip: ElementId, lines: &'lines [TooltipLine], pointer: [f32; 2], viewport_size: [f32; 2], content_measurer: &dyn ContentMeasurer) -> Vec<PaintCommand> {
    let mut painter = Painter { input, content_measurer, commands: Vec::new() };
    let Some(style) = input.styles.get(tooltip.index()).filter(|_| !lines.is_empty()) else { return Vec::new() };
    let scale = input.scale;
    let style_of_class = |class: &str| {
        let lender = input.structure.element(tooltip).children.iter().find(|child| input.structure.element(**child).classes.iter().any(|child_class| child_class == class))?;
        input.styles.get(lender.index())
    };
    let style_of_line = |line: &TooltipLine| line.class.and_then(style_of_class).unwrap_or(style);
    let (gap_height, line_height) = (style.number("gap").unwrap_or(DEFAULT_TOOLTIP_GAP) * scale, style.number("line-height").map(|height| height * scale));
    let tooltip_across = alignment_share(style.values("text-align").first());
    // What a class's style leaves open is the tooltip's own. Gives the measured text and its height.
    let measured_text = |line: &'lines TooltipLine| -> (TooltipText<'lines>, f32) {
        let line_style = style_of_line(line);
        let size_pixels = line_style.number("font-size").or(style.number("font-size")).unwrap_or(DEFAULT_FONT_SIZE) * scale;
        let color = line_style.color("text-color").or(style.color("text-color")).unwrap_or(WHITE);
        let [width, height] = content_measurer.text_size(&line.text, size_pixels);
        (TooltipText { text: &line.text, size_pixels, color, width }, height)
    };
    let picture_size = |path: &str| content_measurer.picture_size(path).map(|size| size.map(|side| side * scale));
    let rows: Vec<TooltipRow<'lines>> = lines
        .iter()
        .map(|line| {
            if line.is_gap() {
                return TooltipRow { height: gap_height, ..TooltipRow::default() };
            }
            let (headline, text_height) = measured_text(line);
            let Some(entry) = &line.entry else {
                let pitch = line_height.unwrap_or(text_height);
                return TooltipRow { width: headline.width, height: pitch, pitch, across: tooltip_across, texts: vec![headline], ..TooltipRow::default() };
            };
            let entry_style = style_of_line(line);
            let padding = entry_style.side_lengths("padding").map(|side| side * scale);
            let pitch = entry_style.number("line-height").map(|height| height * scale).or(line_height).unwrap_or(text_height);
            let across = entry_style.values("text-align").first().map_or(tooltip_across, |value| alignment_share(Some(value)));
            let texts: Vec<TooltipText<'lines>> = std::iter::once(headline).chain(entry.details.iter().map(|detail| measured_text(detail).0)).collect();
            let corner = |property: &str| entry_style.number(property).unwrap_or(0.0) * scale;
            let mut pictures = Vec::new();
            let frame = entry_style.text("image").and_then(|path| Some((path, picture_size(path)?))).map(|(path, [width, height])| (path, LayoutRectangle { left: corner("left"), top: corner("top"), width, height }));
            if let Some((path, place)) = frame {
                pictures.push((path.to_owned(), place));
            }
            if let Some((path, [width, height])) = entry.icon.as_deref().and_then(|path| Some((path, picture_size(path)?))) {
                let place = frame.map_or([corner("left"), corner("top")], |(_, frame)| [frame.left + (frame.width - width) / 2.0, frame.top + (frame.height - height) / 2.0]);
                pictures.push((path.to_owned(), LayoutRectangle { left: place[0].round(), top: place[1].round(), width, height }));
            }
            let widest_text = texts.iter().map(|text| text.width).fold(0.0, f32::max);
            let content_height = padding[0] + texts.len() as f32 * pitch + padding[2];
            let height = content_height.max(entry_style.number("height").unwrap_or(0.0) * scale);
            TooltipRow { width: padding[3] + widest_text + padding[1], height, pitch, padding, across, texts, pictures }
        })
        .collect();
    let [padding_top, padding_right, padding_bottom, padding_left] = style.side_lengths("padding").map(|side| side * scale);
    let widest_row = rows.iter().map(|row| row.width).fold(0.0, f32::max);
    let width = (widest_row + padding_left + padding_right).max(style.number("min-width").unwrap_or(0.0) * scale);
    let height = rows.iter().map(|row| row.height).sum::<f32>() + padding_top + padding_bottom;
    let offset = |property: &str, axis: usize| style.number(property).unwrap_or(DEFAULT_TOOLTIP_OFFSET[axis]) * scale;
    let inside = |position: f32, length: f32, limit: f32| position.min(limit - length).max(0.0).round();
    let rectangle = LayoutRectangle { left: inside(pointer[0] + offset("left", 0), width, viewport_size[0]), top: inside(pointer[1] + offset("top", 1), height, viewport_size[1]), width, height };
    painter.paint_element(tooltip.index(), rectangle, None);
    let (row_left, row_width) = (rectangle.left + padding_left, width - padding_left - padding_right);
    let mut row_top = rectangle.top + padding_top;
    for row in rows {
        for (path, place) in row.pictures {
            let place = LayoutRectangle { left: (row_left + place.left).round(), top: (row_top + place.top).round(), ..place };
            painter.push(tooltip, place, PaintContent::Picture { path, tint: WHITE, frame_insets: None, tiled: false });
        }
        let [text_padding_top, text_padding_right, _, text_padding_left] = row.padding;
        let mut text_top = row_top + text_padding_top;
        for text in row.texts {
            if !text.text.is_empty() {
                let left = row_left + text_padding_left + (row_width - text_padding_left - text_padding_right - text.width) * row.across;
                painter.push(tooltip, LayoutRectangle { left: left.round(), top: text_top.round(), width: text.width, height: row.pitch }, PaintContent::Text { text: text.text.to_owned(), size_pixels: text.size_pixels, color: text.color });
            }
            text_top += row.pitch;
        }
        row_top += row.height;
    }
    painter.commands
}

#[cfg(test)]
#[path = "../../../../tests/unit/client/ui/paint.rs"]
mod tests;
