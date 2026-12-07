//! Column level view of a proto text file (`item_proto.txt`, `mob_proto.txt`, `*_names.txt`) and its writer.
//!
//! Reading reuses the server's own reader (`hyunasf_proto::csv::CsvTable`, port of the original `cCsvFile`), so a
//! tool sees exactly the rows and fields the server sees: lines are trimmed (trailing empty columns disappear), empty
//! and `#` lines are skipped, quoted fields may hold separators. The first row is the header.
//!
//! Writing produces text the same reader reads back into the same fields: tab separated, CRLF line ends, quotes only
//! where a field would otherwise be misread. The original's trailing tabs are not reproduced (the reader drops them).

use hyunasf_proto::csv::CsvTable;

use super::latin1::{decode_latin1, encode_latin1};

/// Field separator of every proto file.
const SEPARATOR: u8 = b'\t';
/// Line end the original files use.
const LINE_END: &[u8] = b"\r\n";

/// One data row: the physical line it started on and its raw (latin1 / EUC-KR) fields.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProtoTextRow {
    pub line: usize,
    pub fields: Vec<Vec<u8>>,
}

impl ProtoTextRow {
    /// The field at `column`, empty when the row is shorter (the reader trimmed trailing empty columns).
    pub fn field(&self, column: usize) -> &[u8] {
        self.fields.get(column).map_or(&[], Vec::as_slice)
    }
}

/// A whole file: header cells and data rows.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ProtoTextTable {
    pub header: Vec<String>,
    pub rows: Vec<ProtoTextRow>,
}

impl ProtoTextTable {
    pub fn parse(source_name: &str, bytes: &[u8]) -> Self {
        let table = CsvTable::parse(source_name, bytes, SEPARATOR);
        let header = table.rows().first().map(|row| row.fields().iter().map(|field| decode_latin1(field)).collect()).unwrap_or_default();
        let rows = table.data_rows().iter().map(|row| ProtoTextRow { line: row.line, fields: row.fields().to_vec() }).collect();
        Self { header, rows }
    }

    /// Position of the header cell `name`.
    pub fn column_index(&self, name: &str) -> Option<usize> {
        self.header.iter().position(|cell| cell == name)
    }

    /// Widest row (header included): the number of columns an export has to carry.
    pub fn column_count(&self) -> usize {
        self.rows.iter().map(|row| row.fields.len()).chain(std::iter::once(self.header.len())).max().unwrap_or(0)
    }

    /// Unique, non-empty names for every column: the header cell, or `COLUMN_<n>` (1-based) when the cell is empty,
    /// repeated or missing. Used as keys in JSON exports.
    pub fn column_keys(&self) -> Vec<String> {
        let mut keys: Vec<String> = Vec::new();
        for column in 0..self.column_count() {
            let cell = self.header.get(column).map(String::as_str).unwrap_or("");
            let key = if cell.is_empty() || keys.iter().any(|key| key == cell) { format!("COLUMN_{}", column + 1) } else { cell.to_string() };
            keys.push(key);
        }
        keys
    }

    /// The file text: header and rows, tab separated, CRLF terminated.
    pub fn to_bytes(&self) -> Vec<u8> {
        let mut output = Vec::new();
        // Header cells come from `decode_latin1` or from an import that already checked them, so they always encode.
        let header: Vec<Vec<u8>> = self.header.iter().map(|cell| encode_latin1(cell).unwrap_or_else(|_| cell.as_bytes().to_vec())).collect();
        write_line(&mut output, &header);
        for row in &self.rows {
            write_line(&mut output, &row.fields);
        }
        output
    }
}

fn write_line(output: &mut Vec<u8>, fields: &[Vec<u8>]) {
    let last = fields.len().saturating_sub(1);
    for (index, field) in fields.iter().enumerate() {
        if index > 0 {
            output.push(SEPARATOR);
        }
        if needs_quotes(field, index == 0, index == last) {
            output.push(b'"');
            for &byte in field {
                if byte == b'"' {
                    output.push(b'"');
                }
                output.push(byte);
            }
            output.push(b'"');
        } else {
            output.extend_from_slice(field);
        }
    }
    output.extend_from_slice(LINE_END);
}

/// Whether the reader would misread `field` written bare: separators, quotes and line breaks inside, a leading `#`
/// (comment line) or blank at the start of the line, a trailing blank at the end of the line (trimmed away).
fn needs_quotes(field: &[u8], is_first: bool, is_last: bool) -> bool {
    let is_blank = |byte: &u8| matches!(byte, b' ' | b'\t' | b'\r' | b'\n');
    field.iter().any(|byte| matches!(byte, b'\t' | b'"' | b'\r' | b'\n'))
        || (is_first && (field.first() == Some(&b'#') || field.first().is_some_and(is_blank)))
        || (is_last && field.last().is_some_and(is_blank))
}

/// A vnum cell: a number or an item range `start~end`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, serde::Serialize)]
pub struct VnumRange {
    pub start: u32,
    /// Equal to `start` for a plain vnum.
    pub end: u32,
}

impl VnumRange {
    /// Parses `123` or `110000~110099` (surrounding blanks allowed). `None` for anything else.
    pub fn parse(cell: &[u8]) -> Option<Self> {
        let text = std::str::from_utf8(cell).ok()?.trim();
        let parse_number = |part: &str| part.trim().parse::<u32>().ok();
        match text.split_once('~') {
            Some((start, end)) => {
                let (start, end) = (parse_number(start)?, parse_number(end)?);
                (start <= end).then_some(Self { start, end })
            }
            None => parse_number(text).map(|vnum| Self { start: vnum, end: vnum }),
        }
    }

    pub fn contains(&self, vnum: u32) -> bool {
        (self.start..=self.end).contains(&vnum)
    }

    pub fn overlaps(&self, other: &Self) -> bool {
        self.start <= other.end && other.start <= self.end
    }
}

impl std::fmt::Display for VnumRange {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        if self.start == self.end { write!(formatter, "{}", self.start) } else { write!(formatter, "{}~{}", self.start, self.end) }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_header_and_rows_like_the_server() {
        let table = ProtoTextTable::parse("test", b"VNUM\tNAME\t\t\r\n# comment\r\n\r\n1\tYang\t\t\r\n2\t\"a\tb\"\r\n");
        assert_eq!(table.header, ["VNUM", "NAME"]);
        assert_eq!(table.rows.len(), 2);
        assert_eq!(table.rows[0].line, 4);
        assert_eq!(table.rows[1].field(1), b"a\tb");
        assert_eq!(table.rows[0].field(5), b"");
    }

    #[test]
    fn written_text_reads_back_the_same() {
        let table = ProtoTextTable {
            header: vec!["VNUM".into(), "NAME".into()],
            rows: vec![
                ProtoTextRow { line: 2, fields: vec![b"1".to_vec(), b"tab\there \"quoted\"".to_vec()] },
                ProtoTextRow { line: 3, fields: vec![b"#2".to_vec(), b"trailing ".to_vec()] },
                ProtoTextRow { line: 4, fields: vec![b"3".to_vec(), vec![0xb5, 0xb7]] },
            ],
        };
        let bytes = table.to_bytes();
        let read_back = ProtoTextTable::parse("test", &bytes);
        assert_eq!(read_back.header, table.header);
        let fields: Vec<_> = read_back.rows.iter().map(|row| row.fields.clone()).collect();
        let expected: Vec<_> = table.rows.iter().map(|row| row.fields.clone()).collect();
        assert_eq!(fields, expected);
        assert!(bytes.starts_with(b"VNUM\tNAME\r\n1\t\"tab\there \"\"quoted\"\"\"\r\n"));
    }

    #[test]
    fn column_keys_are_unique() {
        let table = ProtoTextTable {
            header: vec!["VNUM".into(), "".into(), "VNUM".into()],
            rows: vec![ProtoTextRow { line: 2, fields: vec![vec![]; 4] }],
        };
        assert_eq!(table.column_keys(), ["VNUM", "COLUMN_2", "COLUMN_3", "COLUMN_4"]);
    }

    #[test]
    fn vnum_ranges() {
        assert_eq!(VnumRange::parse(b"12"), Some(VnumRange { start: 12, end: 12 }));
        let range = VnumRange::parse(b"110000~110099").unwrap();
        assert!(range.contains(110050) && !range.contains(110100));
        assert_eq!(range.to_string(), "110000~110099");
        assert!(range.overlaps(&VnumRange { start: 110099, end: 110099 }));
        assert_eq!(VnumRange::parse(b"5~1"), None);
        assert_eq!(VnumRange::parse(b"ITEM_VNUM"), None);
    }
}
