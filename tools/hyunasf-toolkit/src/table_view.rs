//! What the user did to a table: the text filter, the sort order and the selected row, and the list of rows that
//! results from them. Pure: the window code only draws [`TableViewState::visible_rows`].

use std::cmp::Ordering;

use crate::result_model::{Cell, CellValue, TableModel};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SortOrder {
    pub column: usize,
    pub descending: bool,
}

/// Compares text the way people read it: digit runs as numbers (`x:9` before `x:10`), letters without case.
pub fn natural_compare(left: &str, right: &str) -> Ordering {
    let mut left_characters = left.chars().peekable();
    let mut right_characters = right.chars().peekable();
    loop {
        match (left_characters.peek().copied(), right_characters.peek().copied()) {
            (None, None) => return Ordering::Equal,
            (None, Some(_)) => return Ordering::Less,
            (Some(_), None) => return Ordering::Greater,
            (Some(left_character), Some(right_character)) if left_character.is_ascii_digit() && right_character.is_ascii_digit() => {
                let left_digits = take_digits(&mut left_characters);
                let right_digits = take_digits(&mut right_characters);
                let order = left_digits.len().cmp(&right_digits.len()).then_with(|| left_digits.cmp(&right_digits));
                if order != Ordering::Equal {
                    return order;
                }
            }
            (Some(left_character), Some(right_character)) => {
                let order = left_character.to_lowercase().cmp(right_character.to_lowercase());
                if order != Ordering::Equal {
                    return order;
                }
                left_characters.next();
                right_characters.next();
            }
        }
    }
}

/// Takes a run of digits, without leading zeros (so the length orders numbers of any size).
fn take_digits(characters: &mut std::iter::Peekable<std::str::Chars<'_>>) -> String {
    let mut digits = String::new();
    while let Some(digit) = characters.next_if(char::is_ascii_digit) {
        if digit != '0' || !digits.is_empty() {
            digits.push(digit);
        }
    }
    digits
}

/// Order of two cells of one column: numbers, levels and booleans by value, everything else as natural text.
fn compare_cells(left: &Cell, right: &Cell) -> Ordering {
    match (&left.value, &right.value) {
        (CellValue::Number(left_number), CellValue::Number(right_number)) => left_number.total_cmp(right_number),
        (CellValue::Severity(left_severity), CellValue::Severity(right_severity)) => left_severity.cmp(right_severity),
        (CellValue::Boolean(left_boolean), CellValue::Boolean(right_boolean)) => left_boolean.cmp(right_boolean),
        _ => natural_compare(&left.text, &right.text),
    }
}

/// The rows of `table` that contain every word of `filter` (in any cell, without case), in `sort` order. The sort is
/// stable: rows that compare equal keep the order the command printed them in.
pub fn filter_and_sort(table: &TableModel, filter: &str, sort: Option<SortOrder>) -> Vec<usize> {
    let lowercase_filter = filter.to_lowercase();
    let words: Vec<&str> = lowercase_filter.split_whitespace().collect();
    let mut haystack = String::new();
    let mut visible: Vec<usize> = (0..table.rows.len())
        .filter(|row| {
            if words.is_empty() {
                return true;
            }
            haystack.clear();
            for cell in &table.rows[*row] {
                haystack.extend(cell.text.chars().flat_map(char::to_lowercase));
                haystack.push('\u{1f}');
            }
            words.iter().all(|word| haystack.contains(word))
        })
        .collect();
    if let Some(order) = sort.filter(|order| order.column < table.columns.len()) {
        visible.sort_by(|left, right| {
            let ordering = compare_cells(&table.rows[*left][order.column], &table.rows[*right][order.column]);
            if order.descending { ordering.reverse() } else { ordering }
        });
    }
    visible
}

/// The inputs a list of visible rows was computed from.
#[derive(Debug, Clone, PartialEq, Eq)]
struct AppliedView {
    filter: String,
    sort: Option<SortOrder>,
    row_count: usize,
}

/// Filter, sort order and selection of one table, with the resulting rows cached until one of them changes.
#[derive(Debug, Clone, Default)]
pub struct TableViewState {
    pub filter: String,
    sort: Option<SortOrder>,
    /// Index of the selected row in the table model (not in the visible list).
    pub selected_row: Option<usize>,
    applied: Option<AppliedView>,
    visible: Vec<usize>,
}

impl TableViewState {
    pub fn sort(&self) -> Option<SortOrder> {
        self.sort
    }

    /// A click on a column header: ascending, then descending, then back to the original order.
    pub fn toggle_sort(&mut self, column: usize) {
        self.sort = match self.sort {
            Some(SortOrder { column: current, descending: false }) if current == column => Some(SortOrder { column, descending: true }),
            Some(SortOrder { column: current, descending: true }) if current == column => None,
            _ => Some(SortOrder { column, descending: false }),
        };
    }

    /// The model rows to draw, in order; recomputed only when the filter, the sort order or the table changed.
    pub fn visible_rows(&mut self, table: &TableModel) -> &[usize] {
        let wanted = AppliedView { filter: self.filter.clone(), sort: self.sort, row_count: table.rows.len() };
        if self.applied.as_ref() != Some(&wanted) {
            self.visible = filter_and_sort(table, &wanted.filter, wanted.sort);
            self.applied = Some(wanted);
        }
        &self.visible
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;
    use crate::result_model::{ResultDocument, SectionContent};

    fn sample_table() -> TableModel {
        let document = ResultDocument::from_json(json!([
            {"vnum": "10", "name": "Kılıç", "level": 5, "severity": "warning", "loaded": true},
            {"vnum": "9", "name": "long sword", "level": 30, "severity": "error", "loaded": false},
            {"vnum": "110000~110099", "name": "Sword+9", "level": 5, "severity": "info", "loaded": true},
            {"vnum": "2", "name": "İksir", "level": 100, "severity": "error", "loaded": true},
        ]));
        match document.sections.into_iter().next().unwrap().content {
            SectionContent::Table(table) => table,
            other => panic!("not a table: {other:?}"),
        }
    }

    fn sorted(table: &TableModel, column: &str, descending: bool) -> Vec<usize> {
        filter_and_sort(table, "", Some(SortOrder { column: table.column_index(column).unwrap(), descending }))
    }

    #[test]
    fn natural_order_reads_numbers() {
        assert_eq!(natural_compare("x:9", "x:10"), Ordering::Less);
        assert_eq!(natural_compare("file10", "file9"), Ordering::Greater);
        assert_eq!(natural_compare("007", "7"), Ordering::Equal);
        assert_eq!(natural_compare("abc", "ABD"), Ordering::Less);
        assert_eq!(natural_compare("a", "a1"), Ordering::Less);
        assert_eq!(natural_compare("", ""), Ordering::Equal);
        assert_eq!(natural_compare("99999999999999999999999", "100000000000000000000000"), Ordering::Less);
    }

    #[test]
    fn empty_filter_keeps_every_row_in_order() {
        let table = sample_table();
        assert_eq!(filter_and_sort(&table, "  ", None), [0, 1, 2, 3]);
    }

    #[test]
    fn filter_matches_every_word_in_any_cell_without_case() {
        let table = sample_table();
        assert_eq!(filter_and_sort(&table, "SWORD", None), [1, 2]);
        assert_eq!(filter_and_sort(&table, "sword hata", None), [1], "words may match different cells");
        assert_eq!(filter_and_sort(&table, "kılıç", None), [0]);
        assert_eq!(filter_and_sort(&table, "yok-böyle-bir-şey", None), Vec::<usize>::new());
        assert_eq!(filter_and_sort(&table, "9 sword", None), [1, 2]);
    }

    #[test]
    fn text_columns_sort_naturally() {
        let table = sample_table();
        assert_eq!(sorted(&table, "vnum", false), [3, 1, 0, 2]);
        assert_eq!(sorted(&table, "vnum", true), [2, 0, 1, 3]);
    }

    #[test]
    fn typed_columns_sort_by_value_and_stay_stable() {
        let table = sample_table();
        assert_eq!(sorted(&table, "level", false), [0, 2, 1, 3], "numbers, equal rows keep their order");
        assert_eq!(sorted(&table, "severity", false), [1, 3, 0, 2], "errors first");
        assert_eq!(sorted(&table, "loaded", false), [1, 0, 2, 3]);
    }

    #[test]
    fn sort_on_a_missing_column_is_ignored() {
        let table = sample_table();
        assert_eq!(filter_and_sort(&table, "", Some(SortOrder { column: 99, descending: false })), [0, 1, 2, 3]);
    }

    #[test]
    fn header_clicks_cycle_the_sort_order() {
        let mut state = TableViewState::default();
        state.toggle_sort(1);
        assert_eq!(state.sort(), Some(SortOrder { column: 1, descending: false }));
        state.toggle_sort(1);
        assert_eq!(state.sort(), Some(SortOrder { column: 1, descending: true }));
        state.toggle_sort(1);
        assert_eq!(state.sort(), None);
        state.toggle_sort(1);
        state.toggle_sort(2);
        assert_eq!(state.sort(), Some(SortOrder { column: 2, descending: false }));
    }

    #[test]
    fn visible_rows_follow_filter_and_sort_changes() {
        let table = sample_table();
        let mut state = TableViewState::default();
        assert_eq!(state.visible_rows(&table), [0, 1, 2, 3]);
        state.filter = "sword".to_string();
        assert_eq!(state.visible_rows(&table), [1, 2]);
        state.toggle_sort(table.column_index("level").unwrap());
        assert_eq!(state.visible_rows(&table), [2, 1]);
        state.filter.clear();
        assert_eq!(state.visible_rows(&table).len(), 4);
        assert_eq!(state.visible_rows(&TableModel::default()), Vec::<usize>::new(), "a replaced table is noticed");
    }
}
