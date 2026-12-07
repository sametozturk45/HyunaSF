use thiserror::Error;

#[derive(Debug, Error, PartialEq, Eq)]
pub enum ProtoError {
    #[error("{source_name}: line {line} has no column {column} ({column_name})")]
    MissingColumn { source_name: String, line: usize, column: usize, column_name: &'static str },
    #[error("{source_name}: line {line}, column {column} ({column_name}): invalid {kind} `{value}`")]
    InvalidValue { source_name: String, line: usize, column: usize, column_name: &'static str, kind: &'static str, value: String },
    #[error("{source_name}: line {line}: invalid vnum `{value}`")]
    InvalidVnum { source_name: String, line: usize, value: String },
}
