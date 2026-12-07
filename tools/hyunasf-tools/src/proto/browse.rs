//! Rows of a proto file as people want to see them (`proto list`, `proto search`, `proto show`): vnum, display name
//! from the name file, a few summary columns.

use std::collections::BTreeMap;

use serde::Serialize;

use super::kind::{NAME_COLUMN, ProtoKind, VNUM_COLUMN};
use crate::formats::latin1::decode_latin1;
use crate::formats::proto_text::{ProtoTextRow, ProtoTextTable, VnumRange};

/// `vnum -> display name` of a name file (`VNUM<TAB>LOCALE_NAME`). Later rows win, as in the server.
#[derive(Debug, Clone, Default)]
pub struct DisplayNames {
    names: BTreeMap<u32, String>,
}

impl DisplayNames {
    pub fn from_table(table: &ProtoTextTable) -> Self {
        let names = table
            .rows
            .iter()
            .filter_map(|row| Some((VnumRange::parse(row.field(0))?.start, decode_latin1(row.field(1)))))
            .collect();
        Self { names }
    }

    pub fn get(&self, vnum: u32) -> Option<&str> {
        self.names.get(&vnum).map(String::as_str)
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ProtoEntry {
    /// `123` or `110000~110099`; the raw cell when it is not a vnum.
    pub vnum: String,
    /// Name from the name file, empty when missing.
    pub display_name: String,
    /// `ITEM_NAME(K)` / `NAME` (latin1 decoded; Korean names read as mojibake).
    pub internal_name: String,
    /// Value of the kind's type column (`ITEM_WEAPON`, `NPC`), used by `--type`.
    pub type_name: String,
    /// Summary columns of the kind, in order (`ITEM_TYPE`, `SUB_TYPE` / `RANK`, `TYPE`, `LEVEL`).
    pub summary: Vec<String>,
    pub line: usize,
}

/// One entry per row, in file order.
pub fn build_entries(kind: ProtoKind, table: &ProtoTextTable, names: &DisplayNames) -> Vec<ProtoEntry> {
    let summary_columns: Vec<Option<usize>> = kind.summary_columns().iter().map(|column| table.column_index(column)).collect();
    let type_column = table.column_index(kind.type_column());
    table
        .rows
        .iter()
        .map(|row| {
            let range = VnumRange::parse(row.field(VNUM_COLUMN));
            ProtoEntry {
                vnum: range.map_or_else(|| decode_latin1(row.field(VNUM_COLUMN)), |range| range.to_string()),
                display_name: range.and_then(|range| names.get(range.start)).unwrap_or_default().to_string(),
                internal_name: decode_latin1(row.field(NAME_COLUMN)),
                type_name: type_column.map(|column| decode_latin1(row.field(column))).unwrap_or_default(),
                summary: summary_columns.iter().map(|column| column.map(|column| decode_latin1(row.field(column))).unwrap_or_default()).collect(),
                line: row.line,
            }
        })
        .collect()
}

/// What `proto search` looks for.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SearchQuery {
    /// A vnum (also matches item ranges containing it).
    Vnum(u32),
    /// `from-to`: vnums in the range.
    VnumRange(u32, u32),
    /// Case insensitive text in the display or internal name.
    Text(String),
}

impl SearchQuery {
    pub fn parse(text: &str) -> Self {
        let trimmed = text.trim();
        if let Ok(vnum) = trimmed.parse() {
            return Self::Vnum(vnum);
        }
        if let Some((from, to)) = trimmed.split_once('-')
            && let (Ok(from), Ok(to)) = (from.trim().parse(), to.trim().parse())
        {
            return Self::VnumRange(from, to);
        }
        Self::Text(trimmed.to_lowercase())
    }

    pub fn matches(&self, entry: &ProtoEntry) -> bool {
        let range = VnumRange::parse(entry.vnum.as_bytes());
        match self {
            Self::Vnum(vnum) => range.is_some_and(|range| range.contains(*vnum)),
            Self::VnumRange(from, to) => range.is_some_and(|range| range.overlaps(&VnumRange { start: *from, end: *to })),
            Self::Text(text) => entry.display_name.to_lowercase().contains(text) || entry.internal_name.to_lowercase().contains(text),
        }
    }
}

/// The row holding `vnum` (directly or inside an item range); the last one when the vnum is repeated, as the server
/// keeps the last.
pub fn find_row(table: &ProtoTextTable, vnum: u32) -> Option<&ProtoTextRow> {
    table.rows.iter().rev().find(|row| VnumRange::parse(row.field(VNUM_COLUMN)).is_some_and(|range| range.contains(vnum)))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tables() -> (ProtoTextTable, DisplayNames) {
        let proto = ProtoTextTable::parse(
            "item_proto.txt",
            b"ITEM_VNUM~RANGE\tITEM_NAME(K)\tITEM_TYPE\tSUB_TYPE\r\n10\tsword\tITEM_WEAPON\tWEAPON_SWORD\r\n110000~110099\tring\tITEM_RING\t0\r\n",
        );
        let names = DisplayNames::from_table(&ProtoTextTable::parse("item_names.txt", b"VNUM\tLOCALE_NAME\r\n10\tSword+0\r\n"));
        (proto, names)
    }

    #[test]
    fn entries_have_names_and_summaries() {
        let (proto, names) = tables();
        let entries = build_entries(ProtoKind::Item, &proto, &names);
        assert_eq!(entries[0].display_name, "Sword+0");
        assert_eq!(entries[0].summary, ["ITEM_WEAPON", "WEAPON_SWORD"]);
        assert_eq!(entries[0].type_name, "ITEM_WEAPON");
        assert_eq!(entries[1].vnum, "110000~110099");
        assert_eq!(entries[1].display_name, "");
    }

    #[test]
    fn search_queries() {
        let (proto, names) = tables();
        let entries = build_entries(ProtoKind::Item, &proto, &names);
        let hits = |query: &str| entries.iter().filter(|entry| SearchQuery::parse(query).matches(entry)).count();
        assert_eq!(hits("10"), 1);
        assert_eq!(hits("110050"), 1);
        assert_eq!(hits("5-20"), 1);
        assert_eq!(hits("SWORD"), 1);
        assert_eq!(hits("ring"), 1);
        assert_eq!(hits("nothing"), 0);
        assert_eq!(find_row(&proto, 110001).unwrap().line, 3);
        assert!(find_row(&proto, 11).is_none());
    }
}
