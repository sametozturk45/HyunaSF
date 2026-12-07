//! The cells of a slot part (`slot`: one cell, `slots`: a grid) and what lies in them.
//!
//! | Property | Values | Meaning |
//! |---|---|---|
//! | `columns` `rows` | count | cells across and down (1 without) |
//! | `cell-size` | 1 or 2 lengths (both; width height) | size of a cell; without it the cells share the part's rectangle |
//! | `gap` | 1 or 2 lengths (both; row column) | space between cells |
//! | `cell-highlight` | color | laid over the cell under the pointer |
//! | `item-mark` | color or picture path | laid over every marked item (a new one, one that is switched on) |
//! | `item-dim` | color | laid over every dimmed item (one that is there but does not count right now) |
//! | `item-rest` | color | laid over the part of a resting item that still has to pass (a skill's cool down) |
//!
//! A slot part with `cell-size` and no `width` / `height` is as large as its cells.

use crate::layout::LayoutRectangle;
use crate::style::ComputedStyle;
use crate::value::Value;

/// One line of a tooltip. The logic says what kind of line it is (`class`: a title, a bonus, something the
/// character cannot use...), the theme what such a line looks like: a `text` child of the tooltip part with that
/// class lends the line its style (`tooltip#item-tooltip { text.title text.positive }`). A line without a class,
/// or with one the theme does not know, looks like the tooltip itself.
///
/// A line can be the headline of an *entry* ([`TooltipEntry`]: a socket with the stone in it).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TooltipLine {
    pub text: String,
    pub class: Option<&'static str>,
    pub entry: Option<TooltipEntry>,
}

/// What makes a tooltip line an entry: a picture beside it and lines of its own under it (a stone in a socket:
/// its picture, its name, what it gives). How an entry is laid out is its class's style; see
/// [`crate::paint::tooltip_commands`].
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct TooltipEntry {
    /// Path of the picture shown with the entry.
    pub icon: Option<String>,
    /// The lines that stand under the headline; each has its own class.
    pub details: Vec<TooltipLine>,
}

impl TooltipLine {
    pub fn plain(text: impl Into<String>) -> Self {
        Self { text: text.into(), class: None, entry: None }
    }

    pub fn classed(text: impl Into<String>, class: &'static str) -> Self {
        Self { class: Some(class), ..Self::plain(text) }
    }

    /// An entry: a headline with a picture beside it (when it has one) and `details` under the headline.
    pub fn entry(text: impl Into<String>, class: &'static str, icon: Option<String>, details: Vec<TooltipLine>) -> Self {
        Self { entry: Some(TooltipEntry { icon, details }), ..Self::classed(text, class) }
    }

    /// A little room between two groups of lines (the tooltip's `gap`).
    pub fn gap() -> Self {
        Self::plain("")
    }

    pub fn is_gap(&self) -> bool {
        self.text.is_empty() && self.entry.is_none()
    }

    /// The lines of a plain text.
    pub fn lines_of(text: &str) -> Vec<Self> {
        text.lines().map(Self::plain).collect()
    }
}

/// An item lying in a slot part, as the screen's logic describes it.
#[derive(Debug, Clone, PartialEq)]
pub struct SlotItem {
    /// The cell its top is in; cells count row by row from the top left one.
    pub cell: usize,
    /// Path of the item's picture.
    pub icon: String,
    /// How many cells the item is high (1 to 3 in the game).
    pub height_cells: u32,
    /// Drawn in the bottom right corner of the item (a stack's count).
    pub count_text: Option<String>,
    /// Shown by the slot part's `tooltip` child while the pointer is on the item; empty for no tooltip.
    pub tooltip: Vec<TooltipLine>,
    /// Stands out among the others (the slot part's `item-mark`): newly arrived, switched on...
    pub is_marked: bool,
    /// Held back among the others (the slot part's `item-dim` is laid over it): there, but not what counts now
    /// (the looks of a skill at the grades the character is not at).
    pub is_dimmed: bool,
    /// How much of its rest the item still has before it can be used again, from 1 (just used) down to 0 (ready);
    /// the slot part's `item-rest` is laid over that share of it, from the top.
    pub rest_share: f32,
}

impl SlotItem {
    /// An item one cell high without count or tooltip.
    pub fn new(cell: usize, icon: impl Into<String>) -> Self {
        Self { cell, icon: icon.into(), height_cells: 1, count_text: None, tooltip: Vec::new(), is_marked: false, is_dimmed: false, rest_share: 0.0 }
    }
}

/// The cells of a slot part as its style describes them, at interface scale 1.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SlotGridStyle {
    pub columns: u32,
    pub rows: u32,
    /// Width and height of a cell; `None` when the cells share the part's rectangle.
    pub cell_size: Option<[f32; 2]>,
    /// Space between columns and between rows.
    pub gap: [f32; 2],
}

impl SlotGridStyle {
    pub fn from_style(style: &ComputedStyle) -> Self {
        let count = |property: &str| style.number(property).map_or(1, |count| count.max(1.0) as u32);
        let pair = |property: &str| match style.values(property) {
            [Value::Number(first), Value::Number(second), ..] => Some([*first, *second]),
            [Value::Number(both)] => Some([*both, *both]),
            _ => None,
        };
        // `gap` is row gap, then column gap, as for flowing parts.
        let gap = pair("gap").map_or([0.0, 0.0], |[row_gap, column_gap]| [column_gap, row_gap]);
        Self { columns: count("columns"), rows: count("rows"), cell_size: pair("cell-size"), gap }
    }

    /// Width and height of all cells together, when the style fixes the size of a cell.
    pub fn content_size(&self) -> Option<[f32; 2]> {
        let [cell_width, cell_height] = self.cell_size?;
        let along = |count: u32, cell: f32, gap: f32| count as f32 * cell + count.saturating_sub(1) as f32 * gap;
        Some([along(self.columns, cell_width, self.gap[0]), along(self.rows, cell_height, self.gap[1])])
    }

    /// The cells on the surface, inside the part's rectangle.
    pub fn resolve(&self, rectangle: LayoutRectangle, scale: f32) -> SlotGrid {
        let gap = self.gap.map(|gap| gap * scale);
        let shared = |length: f32, count: u32, gap: f32| ((length - count.saturating_sub(1) as f32 * gap) / count as f32).max(0.0);
        let cell_size = self.cell_size.map_or([shared(rectangle.width, self.columns, gap[0]), shared(rectangle.height, self.rows, gap[1])], |cell_size| cell_size.map(|side| side * scale));
        SlotGrid { origin: [rectangle.left, rectangle.top], columns: self.columns, rows: self.rows, cell_size, gap }
    }
}

/// The cells of a slot part on the surface, in physical pixels.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SlotGrid {
    origin: [f32; 2],
    columns: u32,
    rows: u32,
    cell_size: [f32; 2],
    gap: [f32; 2],
}

impl SlotGrid {
    pub fn cell_count(&self) -> usize {
        (self.columns * self.rows) as usize
    }

    /// Where `cell` is; `None` for a cell the grid does not have.
    pub fn cell_rectangle(&self, cell: usize) -> Option<LayoutRectangle> {
        self.item_rectangle(cell, 1)
    }

    /// Where an item whose top is in `cell` and which is `height_cells` high is drawn (it covers the gaps between
    /// its cells too).
    pub fn item_rectangle(&self, cell: usize, height_cells: u32) -> Option<LayoutRectangle> {
        if cell >= self.cell_count() {
            return None;
        }
        let (column, row) = ((cell as u32 % self.columns) as f32, (cell as u32 / self.columns) as f32);
        let height_cells = height_cells.max(1) as f32;
        Some(LayoutRectangle {
            left: self.origin[0] + column * (self.cell_size[0] + self.gap[0]),
            top: self.origin[1] + row * (self.cell_size[1] + self.gap[1]),
            width: self.cell_size[0],
            height: height_cells * self.cell_size[1] + (height_cells - 1.0) * self.gap[1],
        })
    }

    /// The cell at `point`; `None` outside the grid and in the gaps between cells.
    pub fn cell_at(&self, point: [f32; 2]) -> Option<usize> {
        let along = |axis: usize, count: u32| {
            let pitch = self.cell_size[axis] + self.gap[axis];
            let distance = point[axis] - self.origin[axis];
            if distance < 0.0 || pitch <= 0.0 {
                return None;
            }
            let index = (distance / pitch).floor();
            (index < count as f32 && distance - index * pitch < self.cell_size[axis]).then_some(index as u32)
        };
        let (column, row) = (along(0, self.columns)?, along(1, self.rows)?);
        Some((row * self.columns + column) as usize)
    }
}

/// The item among `items` that covers `cell`: its own cell or, for a high item, one of the cells below it in the
/// same column.
pub fn item_covering(items: &[SlotItem], cell: usize, columns: u32) -> Option<&SlotItem> {
    let columns = columns.max(1) as usize;
    items.iter().find(|item| cell >= item.cell && (cell - item.cell).is_multiple_of(columns) && (cell - item.cell) / columns < item.height_cells.max(1) as usize)
}

impl SlotGridStyle {
    /// See [`item_covering`].
    pub fn item_covering<'items>(&self, items: &'items [SlotItem], cell: usize) -> Option<&'items SlotItem> {
        item_covering(items, cell, self.columns)
    }
}

#[cfg(test)]
#[path = "../../../../tests/unit/client/ui/slots.rs"]
mod tests;
