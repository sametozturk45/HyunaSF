//! Where every part is on the surface: the layout properties of the computed styles, handed to the `taffy` layout
//! engine (the flexbox and grid rules of CSS).
//!
//! | Property | Values | Meaning |
//! |---|---|---|
//! | `display` | `flex` (default), `grid`, `none` | how the part arranges its children; `none` removes it |
//! | `position` | `flow` (default), `absolute` | placed by its parent's arrangement, or by `left` / `top` / `right` / `bottom` inside the parent |
//! | `left` `top` `right` `bottom` | length, percentage | distance from the parent's edge (absolute parts) |
//! | `width` `height`, `min-…`, `max-…` | length, percentage, `auto` | |
//! | `margin`, `padding` | 1, 2 or 4 lengths (all; vertical horizontal; top right bottom left) | |
//! | `direction` | `row` (default), `column` | main axis of a flex part |
//! | `wrap` | `wrap`, `nowrap` (default) | |
//! | `gap` | 1 or 2 lengths (both; row column) | space between children |
//! | `align`, `align-self` | `start` `end` `center` `stretch` | across the main axis |
//! | `justify` | `start` `end` `center` `between` `around` `evenly` | along the main axis |
//! | `grow` `shrink` | number | share of free space taken / given up |
//! | `basis` | length, percentage, `auto` | size before growing and shrinking |
//! | `columns` `rows` | count | a grid's equally sized tracks |
//! | `font-size` | length | height of a text part's letters (it sizes the part) |
//! | `text-wrap` | `nowrap` (default), `wrap` | `wrap` breaks a text that is wider than its part into lines (`text_wrap.rs`), so the part gets as high as its lines |
//! | `line-height` | length | from one line of a wrapped text to the next; the height of the letters without |
//! | `image` | picture path | a part without `width` / `height` is as large as its picture |
//! | `cell-size` | 1 or 2 lengths | a slot part without `width` / `height` is as large as its cells (`slots.rs`) |
//!
//! A `list` part always puts its rows under each other and never squeezes them: rows that do not fit reach
//! beyond its box, where the view cuts them off and scrolls them (`list.rs`). Its row templates take no room.
//!
//! A `tooltip` part is always taken out of the flow and its `left` / `top` are not a place in its parent: they are
//! its distance from the pointer when it is shown (`paint.rs`).
//!
//! Lengths are pixels at interface scale 1; the scale multiplies them here, so the result is in physical pixels.

use taffy::prelude::{AlignContent, AlignItems, AvailableSpace, Dimension, Display, FlexDirection, FlexWrap, LengthPercentage, LengthPercentageAuto, NodeId, Position, Rect, Size, TaffyTree};

use crate::kinds;
use crate::slots::SlotGridStyle;
use crate::structure::{ElementId, Structure};
use crate::style::ComputedStyle;
use crate::text_wrap::{self, WrappedText};
use crate::value::Value;

/// Letter height of a text part whose style names none, at interface scale 1.
pub const DEFAULT_FONT_SIZE: f32 = 12.0;

/// Tells the layout how much room a part's content takes by itself. The renderer's font and the picture files
/// answer this in the game.
pub trait ContentMeasurer {
    /// Width and height of `text` at `size_pixels` (physical pixels).
    fn text_size(&self, text: &str, size_pixels: f32) -> [f32; 2];

    /// Width and height of the picture at `path` in its own pixels; `None` when it can not be read.
    fn picture_size(&self, path: &str) -> Option<[f32; 2]>;
}

/// A part's place on the surface, in physical pixels from the top left corner.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct LayoutRectangle {
    pub left: f32,
    pub top: f32,
    pub width: f32,
    pub height: f32,
}

/// Reads the layout properties of one style into the layout engine's terms.
struct StyleReader<'style> {
    style: &'style ComputedStyle,
    scale: f32,
    /// The size of the part's content (its picture, the cells of a slot part) at interface scale 1: its width and
    /// height unless the style sets them.
    content_size: Option<[f32; 2]>,
    /// The part is a tooltip: out of the flow, placed by the pointer instead of by its style.
    is_tooltip: bool,
    /// The part is a list: its rows stand under each other and may reach beyond its box.
    is_list: bool,
    /// The part is a row of a list: it keeps its height however many rows there are.
    is_list_row: bool,
}

impl StyleReader<'_> {
    fn length(&self, value: &Value) -> Option<LengthPercentage> {
        match value {
            Value::Number(pixels) => Some(LengthPercentage::length(pixels * self.scale)),
            Value::Percent(share) => Some(LengthPercentage::percent(*share)),
            _ => None,
        }
    }

    fn length_or_auto(&self, value: Option<&Value>) -> LengthPercentageAuto {
        match value {
            Some(Value::Number(pixels)) => LengthPercentageAuto::length(pixels * self.scale),
            Some(Value::Percent(share)) => LengthPercentageAuto::percent(*share),
            _ => LengthPercentageAuto::auto(),
        }
    }

    fn dimension(&self, property: &str) -> Dimension {
        match self.style.values(property).first() {
            Some(Value::Number(pixels)) => Dimension::length(pixels * self.scale),
            Some(Value::Percent(share)) => Dimension::percent(*share),
            _ => Dimension::auto(),
        }
    }

    /// The part's width (`axis` 0) or height (1): what the style says, else the size of its content.
    fn size_along(&self, property: &str, axis: usize) -> Dimension {
        match (self.style.values(property).first(), self.content_size) {
            (None, Some(content_size)) => Dimension::length(content_size[axis] * self.scale),
            _ => self.dimension(property),
        }
    }

    fn edge(&self, property: &str) -> LengthPercentageAuto {
        self.length_or_auto(self.style.values(property).first())
    }

    fn margin(&self) -> Rect<LengthPercentageAuto> {
        let [top, right, bottom, left] = self.style.sides("margin").map(|side| side.map_or(LengthPercentageAuto::length(0.0), |value| self.length_or_auto(Some(value))));
        Rect { left, right, top, bottom }
    }

    fn padding(&self) -> Rect<LengthPercentage> {
        let [top, right, bottom, left] = self.style.sides("padding").map(|side| side.and_then(|value| self.length(value)).unwrap_or(LengthPercentage::length(0.0)));
        Rect { left, right, top, bottom }
    }

    fn gap(&self) -> Size<LengthPercentage> {
        let values = self.style.values("gap");
        let gap = |index: usize| values.get(index).or(values.first()).and_then(|value| self.length(value)).unwrap_or(LengthPercentage::length(0.0));
        // One value spaces rows and columns alike; two are row gap, then column gap.
        Size { height: gap(0), width: gap(1) }
    }

    fn align_items(&self, property: &str) -> Option<AlignItems> {
        match self.style.keyword(property)? {
            "start" => Some(AlignItems::START),
            "end" => Some(AlignItems::END),
            "center" => Some(AlignItems::CENTER),
            "stretch" => Some(AlignItems::STRETCH),
            _ => None,
        }
    }

    fn justify_content(&self) -> Option<AlignContent> {
        match self.style.keyword("justify")? {
            "start" => Some(AlignContent::START),
            "end" => Some(AlignContent::END),
            "center" => Some(AlignContent::CENTER),
            "between" => Some(AlignContent::SPACE_BETWEEN),
            "around" => Some(AlignContent::SPACE_AROUND),
            "evenly" => Some(AlignContent::SPACE_EVENLY),
            _ => None,
        }
    }

    fn track_count(&self, property: &str) -> u16 {
        self.style.number(property).map_or(0, |count| count.max(0.0) as u16)
    }

    fn layout_style(&self) -> taffy::Style {
        let mut layout_style = taffy::Style {
            display: match self.style.keyword("display") {
                Some("grid") => Display::Grid,
                Some("none") => Display::None,
                _ => Display::Flex,
            },
            position: if self.is_tooltip || self.style.keyword("position") == Some("absolute") { Position::Absolute } else { Position::Relative },
            inset: if self.is_tooltip { Rect { left: self.length_or_auto(None), right: self.length_or_auto(None), top: self.length_or_auto(None), bottom: self.length_or_auto(None) } } else { Rect { left: self.edge("left"), right: self.edge("right"), top: self.edge("top"), bottom: self.edge("bottom") } },
            size: Size { width: self.size_along("width", 0), height: self.size_along("height", 1) },
            min_size: Size { width: self.edge("min-width"), height: self.edge("min-height") },
            max_size: Size { width: self.edge("max-width"), height: self.edge("max-height") },
            margin: self.margin(),
            padding: self.padding(),
            gap: self.gap(),
            flex_direction: if self.style.keyword("direction") == Some("column") { FlexDirection::Column } else { FlexDirection::Row },
            flex_wrap: if self.style.keyword("wrap") == Some("wrap") { FlexWrap::Wrap } else { FlexWrap::NoWrap },
            flex_grow: self.style.number("grow").unwrap_or(0.0),
            flex_shrink: self.style.number("shrink").unwrap_or(1.0),
            flex_basis: self.dimension("basis"),
            align_self: self.align_items("align-self"),
            grid_template_columns: taffy::style_helpers::evenly_sized_tracks(self.track_count("columns")),
            grid_template_rows: taffy::style_helpers::evenly_sized_tracks(self.track_count("rows")),
            ..taffy::Style::default()
        };
        if self.is_list {
            layout_style.flex_direction = FlexDirection::Column;
            layout_style.flex_wrap = FlexWrap::NoWrap;
            // What does not fit is cut off, so the rows do not make the list taller than its place.
            layout_style.overflow.y = taffy::Overflow::Hidden;
        }
        if self.is_list_row {
            layout_style.flex_shrink = 0.0;
        }
        if let Some(align_items) = self.align_items("align") {
            layout_style.align_items = align_items;
        }
        if let Some(justify_content) = self.justify_content() {
            layout_style.justify_content = justify_content;
        }
        layout_style
    }
}

/// What the layout engine remembers about a text part so it can ask for its size.
struct MeasuredText<'content> {
    text: &'content str,
    size_pixels: f32,
    /// How far apart the lines are when the text is broken into lines; `None` for a text of one line.
    wrapping_line_height: Option<Option<f32>>,
}

impl MeasuredText<'_> {
    /// The room the text takes when it is offered `available_width`.
    fn size(&self, available_width: AvailableSpace, content_measurer: &dyn ContentMeasurer) -> [f32; 2] {
        let Some(line_height) = self.wrapping_line_height else { return content_measurer.text_size(self.text, self.size_pixels) };
        let width_limit = match available_width {
            AvailableSpace::Definite(width) => width,
            AvailableSpace::MinContent => 0.0,
            AvailableSpace::MaxContent => f32::INFINITY,
        };
        WrappedText::new(self.text, width_limit, self.size_pixels, line_height, content_measurer).size()
    }
}

/// Places every part of `structure` on a surface of `viewport_size` physical pixels. `styles` and `texts` are by
/// [`ElementId::index`]: each part's computed style, and the text it shows right now (`None` for none). The result
/// is by the same index; a part with `display: none`, or inside one, has an empty rectangle.
pub fn compute_layout(structure: &Structure, styles: &[ComputedStyle], texts: &[Option<String>], viewport_size: [f32; 2], scale: f32, content_measurer: &dyn ContentMeasurer) -> Vec<LayoutRectangle> {
    let mut tree: TaffyTree<MeasuredText<'_>> = TaffyTree::new();
    let default_style = ComputedStyle::default();
    // Children are made before their parents: the structure lists parents first, so it is walked backwards.
    let mut nodes: Vec<Option<NodeId>> = vec![None; structure.elements().len()];
    for (index, element) in structure.elements().iter().enumerate().rev() {
        // A row template is not a part of its own: only its copies are placed.
        if element.is_template {
            continue;
        }
        let style = styles.get(index).unwrap_or(&default_style);
        let cells_size = if kinds::holds_items(&element.kind) { SlotGridStyle::from_style(style).content_size() } else { None };
        // A part that is not shown takes no room: its picture is not even looked at (it may not exist).
        let shown_picture = style.text("image").filter(|_| style.keyword("display") != Some("none"));
        let content_size = cells_size.or_else(|| shown_picture.and_then(|path| content_measurer.picture_size(path)));
        let layout_style = StyleReader { style, scale, content_size, is_tooltip: element.kind == kinds::TOOLTIP, is_list: element.kind == kinds::LIST, is_list_row: element.list_row.is_some() }.layout_style();
        let text = texts.get(index).and_then(|text| text.as_deref()).filter(|_| kinds::shows_text(&element.kind));
        let node = match text {
            Some(text) => tree.new_leaf_with_context(layout_style, MeasuredText { text, size_pixels: style.number("font-size").unwrap_or(DEFAULT_FONT_SIZE) * scale, wrapping_line_height: text_wrap::wrapping_line_height(style, scale) }),
            None => {
                let children: Vec<NodeId> = element.children.iter().filter_map(|child| nodes[child.index()]).collect();
                tree.new_with_children(layout_style, &children)
            }
        };
        nodes[index] = node.ok();
    }

    // The surface itself is the parent of the structure's top parts.
    let [viewport_width, viewport_height] = viewport_size;
    let viewport_style = taffy::Style { size: Size { width: Dimension::length(viewport_width), height: Dimension::length(viewport_height) }, ..taffy::Style::default() };
    let root_nodes: Vec<NodeId> = structure.roots().iter().filter_map(|root| nodes[root.index()]).collect();
    let mut rectangles = vec![LayoutRectangle::default(); structure.elements().len()];
    let Ok(viewport_node) = tree.new_with_children(viewport_style, &root_nodes) else { return rectangles };
    let available_space = Size { width: AvailableSpace::Definite(viewport_width), height: AvailableSpace::Definite(viewport_height) };
    let measured = tree.compute_layout_with_measure(viewport_node, available_space, |inputs, _, measured_text, layout_style| {
        taffy::compute_leaf_layout(inputs, layout_style, |_, _| 0.0, |known_dimensions, available_space| {
            let [width, height] = measured_text.map_or([0.0, 0.0], |measured_text| measured_text.size(known_dimensions.width.map_or(available_space.width, AvailableSpace::Definite), content_measurer));
            Size { width: known_dimensions.width.unwrap_or(width), height: known_dimensions.height.unwrap_or(height) }
        })
    });
    if measured.is_err() {
        return rectangles;
    }

    // The engine reports each part relative to its parent; parents come first, so their place is known by then.
    for (index, element) in structure.elements().iter().enumerate() {
        let Some(layout) = nodes[index].and_then(|node| tree.layout(node).ok()) else { continue };
        let parent_origin = element.parent.map_or([0.0, 0.0], |parent: ElementId| [rectangles[parent.index()].left, rectangles[parent.index()].top]);
        rectangles[index] = LayoutRectangle { left: parent_origin[0] + layout.location.x, top: parent_origin[1] + layout.location.y, width: layout.size.width, height: layout.size.height };
    }
    rectangles
}

/// Which parts are not shown at all, by [`ElementId::index`]: those with `display: none` and everything inside them.
pub fn hidden_elements(structure: &Structure, styles: &[ComputedStyle]) -> Vec<bool> {
    let mut hidden = vec![false; structure.elements().len()];
    // Parents come first, so a parent's answer is known when its children ask.
    for (index, element) in structure.elements().iter().enumerate() {
        let hides_itself = styles.get(index).is_some_and(|style| style.keyword("display") == Some("none"));
        // What is inside a tooltip is never a part of its own: it lends its style to the tooltip's lines.
        let is_tooltip_line_style = element.parent.is_some_and(|parent| structure.element(parent).kind == kinds::TOOLTIP);
        hidden[index] = hides_itself || is_tooltip_line_style || element.is_template || element.parent.is_some_and(|parent| hidden[parent.index()]);
    }
    hidden
}

#[cfg(test)]
#[path = "../../../../tests/unit/client/ui/layout.rs"]
mod tests;
