//! Row decoding helpers shared by the repositories.
//!
//! Queries `CAST` every numeric column to a signed 64 bit integer, so decoding never depends on the
//! width or signedness of the legacy schema. Text columns are read as raw bytes in the connection
//! charset (latin1), exactly what the game client expects.

use sqlx::Row;
use sqlx::mysql::MySqlRow;

/// A numeric column that the query `CAST` to `SIGNED`. A decode failure is an error: silently
/// substituting 0 would hide schema mismatches.
pub fn signed(row: &MySqlRow, index: usize) -> Result<i64, sqlx::Error> {
    row.try_get::<i64, _>(index)
}

/// Like [`signed`] for a column that can be `NULL` (e.g. the right side of a `LEFT JOIN`).
pub fn optional_signed(row: &MySqlRow, index: usize) -> Result<Option<i64>, sqlx::Error> {
    row.try_get::<Option<i64>, _>(index)
}

/// A nullable numeric column where `NULL` means 0: the original `str_to_number` returned without
/// touching its zero-initialised target when it got a null pointer. (SET columns read with `+0`
/// are `NULL` when the row has no flags.)
pub fn signed_or_zero(row: &MySqlRow, index: usize) -> Result<i64, sqlx::Error> {
    Ok(optional_signed(row, index)?.unwrap_or(0))
}

/// A text or binary column as raw bytes; `NULL` becomes empty (the original would have crashed).
pub fn text_bytes(row: &MySqlRow, index: usize) -> Result<Vec<u8>, sqlx::Error> {
    Ok(row.try_get::<Option<Vec<u8>>, _>(index)?.unwrap_or_default())
}

/// A text column copied into a fixed size C string buffer (truncated like `strlcpy`).
pub fn fixed_text<const CAPACITY: usize>(row: &MySqlRow, index: usize) -> Result<hyunasf_protocol::wire::FixedCString<CAPACITY>, sqlx::Error> {
    Ok(hyunasf_protocol::wire::FixedCString::from_bytes(&text_bytes(row, index)?))
}
