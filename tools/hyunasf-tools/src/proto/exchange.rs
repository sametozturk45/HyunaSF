//! Proto text <-> JSON / CSV, for `proto export` and `proto import`.
//!
//! * JSON: `{"kind": "item", "header": [...header cells...], "rows": [{"ITEM_VNUM~RANGE": "1", ...}, ...]}`. Row keys
//!   are the header cells (`COLUMN_<n>` for empty / repeated cells and for columns past the header), values are the
//!   raw cells as text. Easy to query with `jq`.
//! * CSV: the header line, then one line per row (spreadsheet friendly).
//!
//! Bytes are mapped to text with latin1 (see [`crate::formats::latin1`]), so export followed by import gives back the
//! same fields byte for byte; the server's reader then sees the same rows.

use std::fmt;

use serde_json::{Map, Value, json};

use super::kind::ProtoKind;
use crate::formats::comma_separated::{read_comma_separated, write_comma_separated};
use crate::formats::latin1::{decode_latin1, encode_latin1};
use crate::formats::proto_text::{ProtoTextRow, ProtoTextTable};

/// Exchange file formats.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ExchangeFormat {
    Json,
    CommaSeparated,
}

impl ExchangeFormat {
    pub const NAMES: [&'static str; 2] = ["json", "csv"];

    pub fn from_name(name: &str) -> Option<Self> {
        match name {
            "json" => Some(Self::Json),
            "csv" => Some(Self::CommaSeparated),
            _ => None,
        }
    }

    /// Guesses the format from a file name (`.json`, `.csv`); `None` for proto text.
    pub fn from_file_name(file_name: &str) -> Option<Self> {
        let extension = file_name.rsplit_once('.').map(|(_, extension)| extension.to_ascii_lowercase())?;
        Self::from_name(&extension)
    }
}

/// An exchange file that could not be turned into proto text.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ImportError {
    /// `rows[3]`, `satır 12`, ...
    pub location: String,
    pub message: String,
}

impl fmt::Display for ImportError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(formatter, "{}: {}", self.location, self.message)
    }
}

impl std::error::Error for ImportError {}

fn import_error(location: impl Into<String>, message: impl Into<String>) -> ImportError {
    ImportError { location: location.into(), message: message.into() }
}

pub fn export_json(kind: ProtoKind, table: &ProtoTextTable) -> Value {
    let keys = table.column_keys();
    let rows: Vec<Value> = table
        .rows
        .iter()
        .map(|row| {
            let mut object = Map::new();
            for (column, key) in keys.iter().enumerate() {
                object.insert(key.clone(), Value::String(decode_latin1(row.field(column))));
            }
            Value::Object(object)
        })
        .collect();
    json!({ "kind": kind.name(), "header": table.header, "rows": rows })
}

pub fn export_comma_separated(table: &ProtoTextTable) -> String {
    let column_count = table.column_count();
    let mut records = vec![(0..column_count).map(|column| table.header.get(column).cloned().unwrap_or_default()).collect::<Vec<_>>()];
    records.extend(table.rows.iter().map(|row| (0..column_count).map(|column| decode_latin1(row.field(column))).collect()));
    write_comma_separated(&records)
}

/// Reads a JSON export; also returns the `kind` it declares, if any.
pub fn import_json(text: &str) -> Result<(Option<ProtoKind>, ProtoTextTable), ImportError> {
    let document: Value = serde_json::from_str(text).map_err(|error| import_error(format!("satır {}", error.line()), error.to_string()))?;
    let kind = match document.get("kind") {
        None => None,
        Some(Value::String(name)) => Some(ProtoKind::from_name(name).ok_or_else(|| import_error("kind", format!("bilinmeyen tür '{name}'")))?),
        Some(_) => return Err(import_error("kind", "metin olmalı")),
    };
    let header: Vec<String> = match document.get("header") {
        Some(Value::Array(cells)) => cells
            .iter()
            .enumerate()
            .map(|(index, cell)| cell.as_str().map(String::from).ok_or_else(|| import_error(format!("header[{index}]"), "metin olmalı")))
            .collect::<Result<_, _>>()?,
        _ => return Err(import_error("header", "başlık hücreleri dizisi (header) yok")),
    };
    for (index, cell) in header.iter().enumerate() {
        encode_latin1(cell).map_err(|character| import_error(format!("header[{index}]"), format!("'{character}' latin1 dışında")))?;
    }
    let Some(Value::Array(rows)) = document.get("rows") else {
        return Err(import_error("rows", "satır dizisi (rows) yok"));
    };

    let mut table = ProtoTextTable { header, rows: Vec::new() };
    for (index, row) in rows.iter().enumerate() {
        let location = format!("rows[{index}]");
        let Value::Object(object) = row else { return Err(import_error(location, "nesne olmalı")) };
        let mut fields: Vec<Vec<u8>> = Vec::new();
        for (key, value) in object {
            let column = column_of_key(&table.header, key).ok_or_else(|| import_error(&location, format!("bilinmeyen sütun '{key}'")))?;
            let text = match value {
                Value::String(text) => text.clone(),
                Value::Number(number) => number.to_string(),
                _ => return Err(import_error(&location, format!("'{key}' metin ya da sayı olmalı"))),
            };
            if fields.len() <= column {
                fields.resize(column + 1, Vec::new());
            }
            fields[column] = encode_latin1(&text).map_err(|character| import_error(&location, format!("'{key}': '{character}' latin1 dışında")))?;
        }
        table.rows.push(finish_row(index + 2, fields));
    }
    Ok((kind, table))
}

/// Reads a CSV export: the first record is the header.
pub fn import_comma_separated(text: &str) -> Result<ProtoTextTable, ImportError> {
    let records = read_comma_separated(text).map_err(|error| import_error(format!("satır {}", error.line), error.message))?;
    let mut records = records.into_iter();
    let Some((_, mut header)) = records.next() else { return Err(import_error("satır 1", "dosya boş")) };
    // The export pads the header to the widest row; the original header has no such trailing empty cells.
    while header.last().is_some_and(String::is_empty) {
        header.pop();
    }
    let mut table = ProtoTextTable { header, rows: Vec::new() };
    for (column, cell) in table.header.iter().enumerate() {
        encode_latin1(cell).map_err(|character| import_error("satır 1", format!("sütun {}: '{character}' latin1 dışında", column + 1)))?;
    }
    for (line, record) in records {
        let fields = record
            .iter()
            .enumerate()
            .map(|(column, cell)| {
                encode_latin1(cell).map_err(|character| import_error(format!("satır {line}"), format!("sütun {}: '{character}' latin1 dışında", column + 1)))
            })
            .collect::<Result<Vec<_>, _>>()?;
        table.rows.push(finish_row(line, fields));
    }
    Ok(table)
}

/// The column a JSON key names: the first header cell equal to it, or `COLUMN_<n>`.
fn column_of_key(header: &[String], key: &str) -> Option<usize> {
    if let Some(column) = header.iter().position(|cell| cell == key) {
        return Some(column);
    }
    let number: usize = key.strip_prefix("COLUMN_")?.parse().ok()?;
    number.checked_sub(1)
}

/// Drops trailing empty fields (the server's reader trims them anyway).
fn finish_row(line: usize, mut fields: Vec<Vec<u8>>) -> ProtoTextRow {
    while fields.last().is_some_and(Vec::is_empty) {
        fields.pop();
    }
    ProtoTextRow { line, fields }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample() -> ProtoTextTable {
        ProtoTextTable::parse("sample", b"VNUM\tNAME\t\tFLAG\r\n1\t\xb5\xb7\t\tA | B\r\n2\tx,\"y\"\r\n3\tz\tlost\tF\textra\r\n")
    }

    fn fields(table: &ProtoTextTable) -> Vec<Vec<Vec<u8>>> {
        table.rows.iter().map(|row| row.fields.clone()).collect()
    }

    #[test]
    fn json_round_trip_keeps_every_byte() {
        let table = sample();
        let exported = export_json(ProtoKind::Mob, &table);
        assert_eq!(exported["rows"][0]["NAME"], "\u{b5}\u{b7}");
        assert_eq!(exported["rows"][2]["COLUMN_3"], "lost");
        assert_eq!(exported["rows"][2]["COLUMN_5"], "extra");
        let (kind, imported) = import_json(&exported.to_string()).unwrap();
        assert_eq!(kind, Some(ProtoKind::Mob));
        assert_eq!(imported.header, table.header);
        assert_eq!(fields(&imported), fields(&table));
    }

    #[test]
    fn csv_round_trip_keeps_every_byte() {
        let table = sample();
        let imported = import_comma_separated(&export_comma_separated(&table)).unwrap();
        assert_eq!(imported.header, table.header);
        assert_eq!(fields(&imported), fields(&table));
    }

    #[test]
    fn import_errors_name_the_place() {
        let error = import_json(r#"{"header":["VNUM"],"rows":[{"VNUM":"1"},{"OTHER":"2"}]}"#).unwrap_err();
        assert_eq!(error.location, "rows[1]");
        assert!(import_json(r#"{"header":["VNUM"],"rows":[{"VNUM":"ş"}]}"#).is_err());
        assert!(import_json(r#"{"kind":"pet","header":[],"rows":[]}"#).is_err());
        assert_eq!(import_comma_separated("VNUM\n1,\"a\"b\n").unwrap_err().location, "satır 2");
    }

    #[test]
    fn numbers_are_accepted_in_json() {
        let (_, table) = import_json(r#"{"header":["VNUM","GOLD"],"rows":[{"VNUM":5,"GOLD":"10"}]}"#).unwrap();
        assert_eq!(table.rows[0].fields, [b"5".to_vec(), b"10".to_vec()]);
    }

    #[test]
    fn formats_from_names() {
        assert_eq!(ExchangeFormat::from_file_name("items.JSON"), Some(ExchangeFormat::Json));
        assert_eq!(ExchangeFormat::from_file_name("items.csv"), Some(ExchangeFormat::CommaSeparated));
        assert_eq!(ExchangeFormat::from_file_name("item_proto.txt"), None);
    }
}
