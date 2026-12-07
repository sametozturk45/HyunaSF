//! Geometry of the virtualized card galleries: how many columns fit, how wide the cards become, and which rows are
//! inside the visible part of the scroll area. Pure arithmetic, so the galleries only draw what is on screen.

use std::ops::Range;

/// A grid of equally sized cards that fills the available width.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct GridLayout {
    pub columns: usize,
    pub card_width: f32,
    pub card_height: f32,
    pub gap: f32,
}

impl GridLayout {
    /// As many columns as fit with cards at least `minimum_card_width` wide; the cards then stretch to use the whole
    /// width. There is always at least one column.
    pub fn fit(available_width: f32, minimum_card_width: f32, card_height: f32, gap: f32) -> Self {
        let columns = (((available_width + gap) / (minimum_card_width + gap)).floor() as usize).max(1);
        let card_width = ((available_width - gap * (columns as f32 - 1.0)) / columns as f32).max(1.0);
        Self { columns, card_width, card_height, gap }
    }

    /// Distance between the tops of two consecutive rows.
    pub fn row_pitch(&self) -> f32 {
        self.card_height + self.gap
    }

    pub fn row_count(&self, card_count: usize) -> usize {
        card_count.div_ceil(self.columns)
    }

    /// Height of the whole grid (no gap after the last row).
    pub fn total_height(&self, card_count: usize) -> f32 {
        match self.row_count(card_count) {
            0 => 0.0,
            rows => rows as f32 * self.row_pitch() - self.gap,
        }
    }

    /// Rows that intersect the viewport `[top, bottom)` given relative to the top of the grid.
    pub fn visible_rows(&self, viewport_top: f32, viewport_bottom: f32, card_count: usize) -> Range<usize> {
        let rows = self.row_count(card_count);
        let first = ((viewport_top / self.row_pitch()).floor().max(0.0) as usize).min(rows);
        let last = ((viewport_bottom / self.row_pitch()).ceil().max(0.0) as usize).min(rows);
        first..last.max(first)
    }

    /// Top-left corner of the card at `position`, relative to the top-left of the grid.
    pub fn card_origin(&self, position: usize) -> (f32, f32) {
        let (row, column) = (position / self.columns, position % self.columns);
        (column as f32 * (self.card_width + self.gap), row as f32 * self.row_pitch())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn columns_fill_the_width() {
        let layout = GridLayout::fit(1000.0, 200.0, 100.0, 16.0);
        assert_eq!(layout.columns, 4);
        assert!((layout.card_width * 4.0 + 16.0 * 3.0 - 1000.0).abs() < 0.01);
        assert_eq!(GridLayout::fit(120.0, 200.0, 100.0, 16.0).columns, 1);
        assert_eq!(GridLayout::fit(416.0, 200.0, 100.0, 16.0).columns, 2);
    }

    #[test]
    fn rows_and_heights() {
        let layout = GridLayout::fit(1000.0, 200.0, 100.0, 16.0);
        assert_eq!(layout.row_count(0), 0);
        assert_eq!(layout.row_count(9), 3);
        assert_eq!(layout.total_height(0), 0.0);
        assert_eq!(layout.total_height(9), 3.0 * 116.0 - 16.0);
        assert_eq!(layout.card_origin(5), (layout.card_width + 16.0, 116.0));
    }

    #[test]
    fn only_rows_in_the_viewport_are_visible() {
        let layout = GridLayout::fit(1000.0, 200.0, 100.0, 16.0);
        assert_eq!(layout.visible_rows(0.0, 300.0, 11_600), 0..3);
        assert_eq!(layout.visible_rows(120.0, 400.0, 11_600), 1..4);
        assert_eq!(layout.visible_rows(0.0, 5000.0, 9), 0..3);
        assert_eq!(layout.visible_rows(9000.0, 9500.0, 9), 3..3);
        assert_eq!(layout.visible_rows(-50.0, -10.0, 9), 0..0);
    }
}
