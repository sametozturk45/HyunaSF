//! The values of this machine the compose stack is started with (`src/.env`): the published ports and the key of the
//! management channel. The tools read the same file, so they always look where the stack really is.
//!
//! The file holds secrets: no error of this module carries a value.

use std::path::PathBuf;

use anyhow::{Context, Result};

use crate::context::DataPaths;

/// The text of `src/.env`.
pub struct StackEnvironment {
    path: PathBuf,
    text: String,
}

impl StackEnvironment {
    /// A machine without the file has every value unset, as compose sees it.
    pub fn load(paths: &DataPaths) -> Result<Self> {
        let path = paths.environment_file();
        let text = match std::fs::read_to_string(&path) {
            Ok(text) => text,
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => String::new(),
            Err(error) => return Err(error).with_context(|| format!("{} okunamadı", path.display())),
        };
        Ok(Self::new(path, text))
    }

    pub fn new(path: impl Into<PathBuf>, text: impl Into<String>) -> Self {
        Self { path: path.into(), text: text.into() }
    }

    /// The value of `name`; `None` when it is missing or empty (`${NAME:-default}` treats both alike).
    pub fn value(&self, name: &str) -> Option<&str> {
        value_in(&self.text, name).filter(|value| !value.is_empty())
    }

    /// The port in `name`, or `default` when it is not set.
    pub fn port(&self, name: &str, default: u16) -> Result<u16> {
        match self.value(name) {
            Some(port) => port.parse().ok().with_context(|| format!("{} içindeki {name} bir port numarası değil", self.path.display())),
            None => Ok(default),
        }
    }
}

/// The value of `name` in the text of an `.env` file, as compose reads it: the last line wins, quotes are taken off, and
/// an unquoted value ends at ` #`.
fn value_in<'text>(text: &'text str, name: &str) -> Option<&'text str> {
    let value = text.lines().rev().find_map(|line| {
        let line = line.trim_start();
        let (key, value) = line.strip_prefix("export ").unwrap_or(line).split_once('=')?;
        (key.trim() == name).then_some(value.trim())
    })?;
    for quote in ['"', '\''] {
        if let Some((quoted, _)) = value.strip_prefix(quote).and_then(|rest| rest.split_once(quote)) {
            return Some(quoted);
        }
    }
    if value.starts_with('#') {
        return Some("");
    }
    Some(value.split_once(" #").map_or(value, |(value, _)| value.trim_end()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn values_are_read_as_compose_reads_them() {
        let text = "# KEY=comment\nKEY=first\n OTHER = \"a # b\" # why\nKEY=second # note\nexport QUOTED='x y'\nEMPTY=\nNOTHING= # note\n";
        let environment = StackEnvironment::new(".env", text);
        assert_eq!((environment.value("KEY"), environment.value("OTHER"), environment.value("QUOTED")), (Some("second"), Some("a # b"), Some("x y")));
        assert_eq!((environment.value("EMPTY"), environment.value("NOTHING"), environment.value("MISSING")), (None, None, None));
    }

    #[test]
    fn a_port_that_is_no_number_is_named_without_its_value() {
        let environment = StackEnvironment::new(".env", "GOOD=3307\nBAD=secret\nEMPTY=\n");
        assert_eq!((environment.port("GOOD", 1).unwrap(), environment.port("EMPTY", 2).unwrap(), environment.port("MISSING", 3).unwrap()), (3307, 2, 3));
        let error = format!("{:#}", environment.port("BAD", 1).unwrap_err());
        assert!(error.contains("BAD") && !error.contains("secret"), "{error}");
    }
}
