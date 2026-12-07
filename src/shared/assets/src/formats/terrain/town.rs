//! `<map>/town.txt`: where a map's town (revive / return point) is. Not read by the client; the server uses its
//! first position (HyunaSF: `src/game/src/map_regions.rs`). One line `x y`, or one line per empire; metres from
//! the map origin (100 world units each).
//!
//! ```text
//! 36 177
//! ```
//!
//! Decision: with several lines the order is kept as written; which empire a line belongs to is the server's
//! concern (only 1 of the packs' 9 files has more than one line).

use super::token_text::{client_text_lines, parse_integer, split_line};

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct TownPositions {
    /// Metres from the map origin, in file order; lines with fewer than two values are skipped.
    pub positions: Vec<(i64, i64)>,
}

impl TownPositions {
    pub fn parse(data: &[u8]) -> Self {
        let positions = client_text_lines(data).iter().filter_map(|line| split_line(line)).filter(|tokens| tokens.len() >= 2).map(|tokens| (parse_integer(&tokens[0]), parse_integer(&tokens[1]))).collect();
        Self { positions }
    }

    /// The first position in map units (centimetres), the one the server uses.
    pub fn main_position(&self) -> Option<(i64, i64)> {
        self.positions.first().map(|(x, y)| (x * 100, y * 100))
    }
}

#[cfg(test)]
#[path = "../../../../../../tests/unit/shared/assets/formats/terrain/town.rs"]
mod tests;
