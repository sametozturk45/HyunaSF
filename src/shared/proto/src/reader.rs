//! Sequential column access with error context, shared by the item and mob loaders.

use crate::csv::{CsvRow, parse_c_integer};
use crate::error::ProtoError;

/// Reads the columns of one row in order (the mob loader walks the 71 columns exactly like the
/// original's `col++` sequence).
pub struct ColumnReader<'a> {
    source_name: &'a str,
    row: &'a CsvRow,
    column: usize,
}

impl<'a> ColumnReader<'a> {
    pub fn new(source_name: &'a str, row: &'a CsvRow) -> Self {
        Self { source_name, row, column: 0 }
    }

    pub fn column(&self) -> usize {
        self.column
    }

    /// Raw bytes of the next column.
    pub fn raw(&mut self, column_name: &'static str) -> Result<&'a [u8], ProtoError> {
        let bytes = self.row.raw(self.source_name, self.column, column_name)?;
        self.column += 1;
        Ok(bytes)
    }

    /// Next column as text. Proto keywords are ASCII; other bytes are mapped one to one (latin1).
    pub fn text(&mut self, column_name: &'static str) -> Result<String, ProtoError> {
        Ok(self.raw(column_name)?.iter().map(|byte| char::from(*byte)).collect())
    }

    /// Next column as an integer with `str_to_number` semantics (empty = 0).
    pub fn integer(&mut self, column_name: &'static str) -> Result<i64, ProtoError> {
        Ok(parse_c_integer(self.raw(column_name)?))
    }

    /// Next column as a float (`atof`).
    pub fn float(&mut self, column_name: &'static str) -> Result<f64, ProtoError> {
        Ok(crate::csv::parse_c_float(self.raw(column_name)?))
    }

    /// Skips a column the original ignores (but which must exist).
    pub fn skip(&mut self, column_name: &'static str) -> Result<(), ProtoError> {
        self.raw(column_name).map(|_| ())
    }

    pub fn invalid(&self, column: usize, column_name: &'static str, kind: &'static str, value: &str) -> ProtoError {
        ProtoError::InvalidValue {
            source_name: self.source_name.to_string(),
            line: self.row.line,
            column,
            column_name,
            kind,
            value: value.to_string(),
        }
    }

    pub fn source_name(&self) -> &'a str {
        self.source_name
    }

    pub fn line(&self) -> usize {
        self.row.line
    }
}
