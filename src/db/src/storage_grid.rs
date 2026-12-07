//! Occupancy grid of a safebox or mall page set (port of the original `CGrid`).
//!
//! Cells are addressed by a flat position (`row * width + column`); an item of size `h` occupies
//! `h` rows of one column (the db only ever places width-1 items).

/// Columns of a safebox/mall page.
pub const STORAGE_GRID_WIDTH: usize = 5;
/// Rows each purchased safebox size adds.
pub const STORAGE_ROWS_PER_SIZE: usize = 9;

#[derive(Debug, Clone)]
pub struct OccupancyGrid {
    width: usize,
    height: usize,
    cells: Vec<bool>,
}

impl OccupancyGrid {
    pub fn new(width: usize, height: usize) -> Self {
        Self { width, height, cells: vec![false; width * height] }
    }

    /// Grid of a safebox/mall: five columns, nine rows per purchased size (at least one size).
    pub fn for_storage(size: u8) -> Self {
        Self::new(STORAGE_GRID_WIDTH, usize::from(size.max(1)) * STORAGE_ROWS_PER_SIZE)
    }

    /// Can a `width` x `height` block start at `position`?
    pub fn is_empty(&self, position: usize, width: usize, height: usize) -> bool {
        let row = position / self.width;
        if row + height > self.height || position + width > row * self.width + self.width {
            return false;
        }
        (0..height).all(|offset_row| (0..width).all(|offset_column| !self.cells[position + offset_row * self.width + offset_column]))
    }

    /// Marks the block as taken; `false` (and no change) when it does not fit or overlaps.
    pub fn put(&mut self, position: usize, width: usize, height: usize) -> bool {
        if !self.is_empty(position, width, height) {
            return false;
        }
        for offset_row in 0..height {
            for offset_column in 0..width {
                self.cells[position + offset_row * self.width + offset_column] = true;
            }
        }
        true
    }

    /// First position (row-major) where a `width` x `height` block fits.
    pub fn find_blank(&self, width: usize, height: usize) -> Option<usize> {
        if width > self.width || height > self.height {
            return None;
        }
        (0..self.width * self.height).find(|&position| self.is_empty(position, width, height))
    }
}

#[cfg(test)]
#[path = "../../../tests/unit/db/storage_grid.rs"]
mod tests;
