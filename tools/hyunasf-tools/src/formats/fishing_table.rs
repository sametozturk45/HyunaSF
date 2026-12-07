//! Reader for `fishing.txt` (one row per thing a fishing rod can pull up).
//!
//! The Rust server has no counterpart yet (see `docs/progress/tools-requests.md`) and the header of the file is not
//! readable ASCII, so a row is kept as its name and its numbers in column order. The only structure taken from the
//! data: the first three number columns hold item vnums (or 0).
//!
//! ```text
//! # <header>
//! <name> TAB <number> TAB <number> ...
//! ```

use serde::Serialize;

/// How many of the leading number columns hold item vnums.
pub const FISHING_ITEM_VNUM_COLUMNS: usize = 3;

/// One data row.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct FishingRow {
    /// 1-based line number.
    pub line: usize,
    /// The first column as written (not ASCII in the original file).
    pub name: String,
    /// File values of the columns after the name, in order. Not interpreted.
    pub raw_values: Vec<i64>,
}

impl FishingRow {
    /// The non-zero values of the columns that hold item vnums, with their column position (0-based).
    pub fn item_vnums(&self) -> impl Iterator<Item = (usize, u32)> + '_ {
        self.raw_values.iter().take(FISHING_ITEM_VNUM_COLUMNS).enumerate().filter_map(|(column, value)| Some((column, u32::try_from(*value).ok().filter(|vnum| *vnum != 0)?)))
    }
}

/// Reads the file: tab separated rows, `#` lines are comments, cells that are not numbers read as 0.
pub fn parse_fishing_table(text: &str) -> Vec<FishingRow> {
    text.lines()
        .enumerate()
        .filter_map(|(line_index, raw_line)| {
            let line = raw_line.trim_end_matches(['\r', '\n']);
            if line.trim().is_empty() || line.starts_with('#') {
                return None;
            }
            let mut cells = line.split('\t');
            let name = cells.next()?.to_string();
            let raw_values: Vec<i64> = cells.map(|cell| cell.trim().parse().unwrap_or(0)).collect();
            (!raw_values.is_empty()).then_some(FishingRow { line: line_index + 1, name, raw_values })
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rows_keep_their_numbers_in_column_order() {
        let rows = parse_fishing_table("# name\tvnum\tdead\tgrill\r\nfish\t27803\t27833\t27863\t1950\t1600\r\nnothing\t0\t0\t0\t3000\r\n\r\n");
        assert_eq!(rows.len(), 2);
        assert_eq!((rows[0].line, rows[0].name.as_str()), (2, "fish"));
        assert_eq!(rows[0].raw_values, [27803, 27833, 27863, 1950, 1600]);
        assert_eq!(rows[0].item_vnums().collect::<Vec<_>>(), [(0, 27803), (1, 27833), (2, 27863)]);
        assert_eq!(rows[1].item_vnums().count(), 0);
    }
}
