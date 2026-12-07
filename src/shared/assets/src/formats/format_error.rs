//! The error every text / script reader of this crate returns: why a file could not be read, as a sentence for the
//! user (Turkish, like the rest of the tool output). Readers prefix the message with the kind of file they read.

use std::fmt;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FormatError(pub String);

impl FormatError {
    pub fn new(message: impl Into<String>) -> Self {
        Self(message.into())
    }
}

impl fmt::Display for FormatError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(formatter, "{}", self.0)
    }
}

impl std::error::Error for FormatError {}

/// Turns a value the client cannot do without into an error naming the file kind and the missing key.
pub fn required<T>(value: Option<T>, file_kind: &str, key: &str) -> Result<T, FormatError> {
    value.ok_or_else(|| FormatError::new(format!("{file_kind}: '{key}' yok ya da geçersiz")))
}
