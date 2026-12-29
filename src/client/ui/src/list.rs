//! Lists: a part whose rows the screen's logic names, as many as there are, and that is scrolled when they do
//! not fit.
//!
//! ```text
//! list#quest-list {
//!     button.category { text.title }
//!     button.quest { text.title  text.counter  text.clock }
//! }
//! ```
//!
//! What a structure file writes inside a `list` part are **row templates**, never parts of their own: one for
//! each sort of row, told apart by their first class. The logic hands the list its rows ([`ListRow`]: which
//! template, which texts, which extra classes); every row becomes a copy of its template, a real part the style
//! file styles like any other (`#quest-list .quest .title`, `:hover`, a `button` row is clicked). The rows stand
//! under each other in the list's own box; what does not fit is cut off at the box and reached by scrolling
//! (the wheel, or a scroll bar the logic ties to the list: [`ScrollBarParts`]).
//!
//! A row's parts have no ids (an id names one part); the logic finds out which row a clicked part belongs to
//! with [`crate::view::ScreenView::list_row_of`].

use crate::structure::ElementId;

/// One row of a list, as the screen's logic describes it.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct ListRow {
    /// The first class of the template the row is a copy of.
    pub template: String,
    /// The texts of the row's parts: the class of a part of the template and what it shows. A part of the row
    /// that is not named keeps the text its template has.
    pub texts: Vec<(String, String)>,
    /// Classes the row has besides its template's (how the logic marks a row: `open`, `selected`).
    pub classes: Vec<String>,
    /// The colors of the texts of the row's parts, where what is shown brings its own color (the lines of a
    /// quest's talk): the class of a part of the template and red, green, blue, alpha. A part that is not named
    /// has the color its style gives it.
    pub text_colors: Vec<(String, [u8; 4])>,
    /// How full the row's gauges are, in hundredths of their own size: the class of a part of the template and how
    /// much of it is shown ([`crate::view::ScreenView::set_filled_share`]). A part that is not named is full.
    pub filled_percents: Vec<(String, u8)>,
    /// The classes of the parts of the template this row does without: they are not shown and take no room, like a
    /// part hidden with [`crate::view::ScreenView::set_hidden`].
    pub left_out_parts: Vec<String>,
}

impl ListRow {
    /// A row made from the template with the class `template`.
    pub fn new(template: impl Into<String>) -> Self {
        Self { template: template.into(), ..Self::default() }
    }

    /// Shows `text` in the row's part with the class `part_class` (the row itself, when the template has it).
    pub fn with_text(mut self, part_class: impl Into<String>, text: impl Into<String>) -> Self {
        self.texts.push((part_class.into(), text.into()));
        self
    }

    /// Shows the text of the row's part with the class `part_class` in `color` (red, green, blue, alpha) instead
    /// of the color of its style.
    pub fn with_text_color(mut self, part_class: impl Into<String>, color: [u8; 4]) -> Self {
        self.text_colors.push((part_class.into(), color));
        self
    }

    /// Shows only `percent` hundredths of the row's part with the class `part_class` (a gauge), from its start.
    pub fn with_filled_percent(mut self, part_class: impl Into<String>, percent: u8) -> Self {
        self.filled_percents.push((part_class.into(), percent.min(100)));
        self
    }

    /// Leaves the row's parts with the class `part_class` out when `is_left_out`.
    pub fn without_part(mut self, part_class: impl Into<String>, is_left_out: bool) -> Self {
        if is_left_out {
            self.left_out_parts.push(part_class.into());
        }
        self
    }

    /// Gives the row the class `class` when `is_present`.
    pub fn with_class(mut self, class: impl Into<String>, is_present: bool) -> Self {
        if is_present {
            self.classes.push(class.into());
        }
        self
    }
}

/// The parts of a scroll bar, by their ids: the logic ties them to a list and the interface does the rest. The
/// handle shows how far the list is scrolled and is dragged to scroll it; the buttons scroll by a step. The
/// handle travels between the two buttons (or the ends of the bar without them) and keeps the size its style
/// gives it. While everything fits the whole bar is not shown.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ScrollBarParts<'ids> {
    /// The part around the others.
    pub bar: &'ids str,
    pub handle: &'ids str,
    /// Scrolls towards the beginning; a theme may leave the buttons out.
    pub up_button: Option<&'ids str>,
    pub down_button: Option<&'ids str>,
}

/// A scroll bar tied to a list, its parts found.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct BoundScrollBar {
    pub list: ElementId,
    pub bar: ElementId,
    pub handle: ElementId,
    pub up_button: Option<ElementId>,
    pub down_button: Option<ElementId>,
}

/// How far a list is scrolled and how far it can be, in physical pixels.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct ListScroll {
    /// How much of the rows is above the list's box.
    pub offset: f32,
    /// The largest offset: how much taller the rows are than the box (zero when they fit).
    pub maximum: f32,
}

impl ListScroll {
    /// The offset as a share of the way, 0 at the beginning and 1 at the end.
    pub fn share(&self) -> f32 {
        if self.maximum > 0.0 { (self.offset / self.maximum).clamp(0.0, 1.0) } else { 0.0 }
    }
}

/// How far one notch of the wheel or one click of a scroll bar button scrolls a list, at interface scale 1.
pub const SCROLL_STEP: f32 = 30.0;

#[cfg(test)]
#[path = "../../../../tests/unit/client/ui/list.rs"]
mod tests;
