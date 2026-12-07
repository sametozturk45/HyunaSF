//! The original `cCsvFile` reader, byte for byte compatible with what the proto files rely on.
//!
//! Rules (ported from `CsvReader.cpp`): every physical line is trimmed of `" \t\r\n"`; empty
//! lines and lines starting with `#` are skipped; fields are split on the separator; a field may
//! be wrapped in quotes (`""` escapes a quote) and then may span lines. Note that trimming also
//! removes *trailing empty columns* (a line ending in tabs has fewer fields than the header).
//!
//! Fields stay raw bytes (latin1): names must reach the client untouched.

use crate::error::ProtoError;

const TRIM_CHARACTERS: &[u8] = b" \t\r\n";
const QUOTE: u8 = b'"';

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CsvRow {
    /// 1-based physical line number where the row started (for error messages).
    pub line: usize,
    fields: Vec<Vec<u8>>,
}

impl CsvRow {
    pub fn len(&self) -> usize {
        self.fields.len()
    }

    pub fn is_empty(&self) -> bool {
        self.fields.is_empty()
    }

    /// Raw bytes of a column, or `MissingColumn` (the original aborted on `std::vector::at`).
    pub fn raw(&self, source_name: &str, column: usize, column_name: &'static str) -> Result<&[u8], ProtoError> {
        self.fields.get(column).map(Vec::as_slice).ok_or_else(|| ProtoError::MissingColumn {
            source_name: source_name.to_string(),
            line: self.line,
            column,
            column_name,
        })
    }

    pub fn fields(&self) -> &[Vec<u8>] {
        &self.fields
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CsvTable {
    pub source_name: String,
    rows: Vec<CsvRow>,
}

impl CsvTable {
    /// Parses `bytes` with the given separator (`b'\t'` for all proto files).
    pub fn parse(source_name: &str, bytes: &[u8], separator: u8) -> Self {
        let mut rows = Vec::new();
        let mut row: Option<CsvRow> = None;
        let mut token: Vec<u8> = Vec::new();
        let mut in_quote = false;

        for (line_index, physical_line) in bytes.split(|byte| *byte == b'\n').enumerate() {
            let line = trim(physical_line);
            if line.is_empty() || (!in_quote && line[0] == b'#') {
                continue;
            }
            // Two trailing spaces guarantee a look-ahead byte for the `""` escape and are cut off again.
            let mut text = line.to_vec();
            text.extend_from_slice(b"  ");

            let mut cursor = 0;
            while cursor < text.len() {
                let byte = text[cursor];
                if in_quote {
                    if byte == QUOTE {
                        if text[cursor + 1] == QUOTE {
                            token.push(QUOTE);
                            cursor += 1;
                        } else {
                            in_quote = false;
                        }
                    } else {
                        token.push(byte);
                    }
                } else {
                    let current = row.get_or_insert_with(|| CsvRow { line: line_index + 1, fields: Vec::new() });
                    if byte == separator {
                        current.fields.push(std::mem::take(&mut token));
                    } else if byte == QUOTE {
                        in_quote = true;
                    } else {
                        token.push(byte);
                    }
                }
                cursor += 1;
            }

            token.truncate(token.len().saturating_sub(2));
            if in_quote {
                // The quoted field continues on the next physical line.
                token.extend_from_slice(b"\r\n");
            } else if let Some(mut finished) = row.take() {
                finished.fields.push(std::mem::take(&mut token));
                rows.push(finished);
            }
        }
        Self { source_name: source_name.to_string(), rows }
    }

    pub fn rows(&self) -> &[CsvRow] {
        &self.rows
    }

    /// All rows after the header row (the loaders always skip the first row).
    pub fn data_rows(&self) -> &[CsvRow] {
        self.rows.get(1..).unwrap_or(&[])
    }
}

fn trim(line: &[u8]) -> &[u8] {
    let start = line.iter().position(|byte| !TRIM_CHARACTERS.contains(byte)).unwrap_or(line.len());
    let end = line.iter().rposition(|byte| !TRIM_CHARACTERS.contains(byte)).map_or(start, |last| last + 1);
    &line[start..end]
}

/// `atoi`/`strtol` semantics used by the original `str_to_number`: optional leading whitespace and
/// sign, then digits; anything else stops the number; no digits means 0. Saturates instead of overflowing.
pub fn parse_c_integer(text: &[u8]) -> i64 {
    let mut index = text.iter().position(|byte| !byte.is_ascii_whitespace()).unwrap_or(text.len());
    let negative = match text.get(index) {
        Some(b'-') => {
            index += 1;
            true
        }
        Some(b'+') => {
            index += 1;
            false
        }
        _ => false,
    };
    let mut value: i64 = 0;
    for digit in text[index..].iter().take_while(|byte| byte.is_ascii_digit()) {
        value = value.saturating_mul(10).saturating_add(i64::from(digit - b'0'));
    }
    if negative { -value } else { value }
}

/// `atof` semantics: the longest valid decimal prefix; 0.0 when there is none.
pub fn parse_c_float(text: &[u8]) -> f64 {
    let text = String::from_utf8_lossy(text);
    let trimmed = text.trim_start();
    (1..=trimmed.len()).rev().filter(|end| trimmed.is_char_boundary(*end)).find_map(|end| trimmed[..end].parse::<f64>().ok()).unwrap_or(0.0)
}

#[cfg(test)]
#[path = "../../../../tests/unit/shared/proto/csv.rs"]
mod tests;
