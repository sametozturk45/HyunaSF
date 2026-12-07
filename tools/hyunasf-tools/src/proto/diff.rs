//! `proto diff`: what changed between two versions of a proto file, row by vnum and cell by column name (so moved
//! columns compare correctly).

use std::collections::BTreeMap;

use serde::Serialize;

use super::kind::VNUM_COLUMN;
use crate::formats::latin1::decode_latin1;
use crate::formats::proto_text::{ProtoTextRow, ProtoTextTable, VnumRange};

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct CellChange {
    pub column: String,
    pub before: String,
    pub after: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ChangedRow {
    pub vnum: String,
    pub changes: Vec<CellChange>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct ProtoDiff {
    /// Header cells that exist only on one side.
    pub columns_removed: Vec<String>,
    pub columns_added: Vec<String>,
    /// Vnums only in the second file.
    pub added: Vec<String>,
    /// Vnums only in the first file.
    pub removed: Vec<String>,
    pub changed: Vec<ChangedRow>,
}

impl ProtoDiff {
    pub fn is_empty(&self) -> bool {
        self.columns_removed.is_empty() && self.columns_added.is_empty() && self.added.is_empty() && self.removed.is_empty() && self.changed.is_empty()
    }
}

/// Rows keyed by vnum (unreadable vnums first, by their raw text; then `VnumRange` order); the last row wins when a
/// vnum repeats.
fn rows_by_vnum(table: &ProtoTextTable) -> BTreeMap<(Option<VnumRange>, String), &ProtoTextRow> {
    table
        .rows
        .iter()
        .map(|row| {
            let raw = decode_latin1(row.field(VNUM_COLUMN));
            ((VnumRange::parse(row.field(VNUM_COLUMN)), raw), row)
        })
        .collect()
}

/// Cells of a row by column key.
fn cells_by_key<'a>(keys: &'a [String], row: &ProtoTextRow) -> BTreeMap<&'a str, String> {
    keys.iter().enumerate().map(|(column, key)| (key.as_str(), decode_latin1(row.field(column)))).collect()
}

pub fn diff_tables(before: &ProtoTextTable, after: &ProtoTextTable) -> ProtoDiff {
    let before_keys = before.column_keys();
    let after_keys = after.column_keys();
    let mut diff = ProtoDiff {
        columns_removed: before_keys.iter().filter(|key| !after_keys.contains(key)).cloned().collect(),
        columns_added: after_keys.iter().filter(|key| !before_keys.contains(key)).cloned().collect(),
        ..ProtoDiff::default()
    };

    let before_rows = rows_by_vnum(before);
    let after_rows = rows_by_vnum(after);
    let display = |key: &(Option<VnumRange>, String)| key.0.map_or_else(|| key.1.clone(), |range| range.to_string());
    for (key, before_row) in &before_rows {
        let Some(after_row) = after_rows.get(key) else {
            diff.removed.push(display(key));
            continue;
        };
        let before_cells = cells_by_key(&before_keys, before_row);
        let after_cells = cells_by_key(&after_keys, after_row);
        // Columns in the order of the second file, then the ones only the first file has.
        let columns = after_keys.iter().chain(before_keys.iter().filter(|key| !after_keys.contains(key)));
        let changes: Vec<CellChange> = columns
            .filter_map(|column| {
                let old = before_cells.get(column.as_str()).cloned().unwrap_or_default();
                let new = after_cells.get(column.as_str()).cloned().unwrap_or_default();
                (old != new).then(|| CellChange { column: column.clone(), before: old, after: new })
            })
            .collect();
        if !changes.is_empty() {
            diff.changed.push(ChangedRow { vnum: display(key), changes });
        }
    }
    diff.added = after_rows.keys().filter(|key| !before_rows.contains_key(*key)).map(display).collect();
    diff
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rows_and_cells_are_compared_by_vnum_and_column_name() {
        let before = ProtoTextTable::parse("a", b"VNUM\tNAME\tLEVEL\r\n1\tdog\t5\r\n2\twolf\t10\r\n3\tbear\t20\r\n");
        // Columns moved, row 2 changed, row 3 removed, row 4 added.
        let after = ProtoTextTable::parse("b", b"VNUM\tLEVEL\tNAME\tEXP\r\n1\t5\tdog\r\n2\t12\twolf\t7\r\n4\t30\tboar\r\n");
        let diff = diff_tables(&before, &after);
        assert_eq!(diff.columns_added, ["EXP"]);
        assert!(diff.columns_removed.is_empty());
        assert_eq!(diff.added, ["4"]);
        assert_eq!(diff.removed, ["3"]);
        assert_eq!(diff.changed.len(), 1);
        assert_eq!(diff.changed[0].vnum, "2");
        let changed_columns: Vec<&str> = diff.changed[0].changes.iter().map(|change| change.column.as_str()).collect();
        assert_eq!(changed_columns, ["LEVEL", "EXP"]);
        assert_eq!(diff.changed[0].changes[0].before, "10");
        assert!(!diff.is_empty());
    }

    #[test]
    fn identical_tables_have_no_diff() {
        let table = ProtoTextTable::parse("a", b"VNUM\tNAME\r\n110000~110099\tring\r\n");
        assert!(diff_tables(&table, &table.clone()).is_empty());
    }
}
