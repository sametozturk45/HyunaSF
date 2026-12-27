//! The lines the HyunaSF services print (`tracing`'s default format, read with `docker logs`): time, level, message and
//! `key=value` fields, with the terminal colours removed. Pure.

use serde::Serialize;

use super::clock::parse_utc_timestamp;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum LogLevel {
    Error,
    Warn,
    Info,
    Debug,
    Trace,
}

impl LogLevel {
    /// The names accepted on the command line, most severe first.
    pub const NAMES: [&'static str; 5] = ["error", "warn", "info", "debug", "trace"];

    pub fn name(self) -> &'static str {
        Self::NAMES[self as usize]
    }

    pub fn from_name(name: &str) -> Option<Self> {
        Some(match name.to_ascii_lowercase().as_str() {
            "error" => Self::Error,
            "warn" => Self::Warn,
            "info" => Self::Info,
            "debug" => Self::Debug,
            "trace" => Self::Trace,
            _ => return None,
        })
    }
}

/// One printed line.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ServerLogLine {
    /// The compose service that printed it (`ch1-core1`).
    pub service: String,
    /// The stamp as printed (UTC), empty for a line without one.
    pub time: String,
    #[serde(skip)]
    pub unix_time: Option<i64>,
    /// `None` for a line in another format (a panic message, output of a library).
    pub level: Option<LogLevel>,
    /// The text after the level, fields included.
    pub message: String,
}

impl ServerLogLine {
    /// Is the line at least as severe as `level`? A line in another format may be a crash message: it always is.
    pub fn is_at_least(&self, level: LogLevel) -> bool {
        self.level.is_none_or(|own| own <= level)
    }

    /// The value of the field `name` (`login=hyuna`); values with spaces are cut at the first one.
    pub fn field(&self, name: &str) -> Option<&str> {
        self.message.split_whitespace().find_map(|word| word.strip_prefix(name)?.strip_prefix('='))
    }
}

/// Removes the terminal's colour sequences (`ESC [ ... letter`).
pub fn without_colours(text: &str) -> String {
    let mut clean = String::with_capacity(text.len());
    let mut characters = text.chars();
    while let Some(character) = characters.next() {
        if character != '\u{1b}' {
            clean.push(character);
        } else if characters.next() == Some('[') {
            characters.by_ref().find(|character| character.is_ascii_alphabetic());
        }
    }
    clean
}

pub fn parse_line(service: &str, line: &str) -> ServerLogLine {
    let clean = without_colours(line);
    let clean = clean.trim_end();
    let unknown = || ServerLogLine { service: service.to_string(), time: String::new(), unix_time: None, level: None, message: clean.to_string() };
    let Some((time, rest)) = clean.split_once(' ') else { return unknown() };
    let Some(unix_time) = parse_utc_timestamp(time) else { return unknown() };
    let (level, message) = rest.trim_start().split_once(' ').unwrap_or((rest.trim_start(), ""));
    let Some(level) = LogLevel::from_name(level) else { return unknown() };
    ServerLogLine { service: service.to_string(), time: time.to_string(), unix_time: Some(unix_time), level: Some(level), message: message.trim_start().to_string() }
}

/// Every line of a service's output, empty ones left out.
pub fn parse_lines(service: &str, output: &str) -> Vec<ServerLogLine> {
    output.lines().filter(|line| !line.trim().is_empty()).map(|line| parse_line(service, line)).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    const LINE: &str = "\u{1b}[2m2026-12-24T16:55:19.358382Z\u{1b}[0m \u{1b}[32m INFO\u{1b}[0m login by key accepted \u{1b}[3mlogin\u{1b}[0m\u{1b}[2m=\u{1b}[0mhyuna \u{1b}[3maccount_id\u{1b}[0m\u{1b}[2m=\u{1b}[0m4";

    #[test]
    fn a_coloured_line_is_taken_apart() {
        let line = parse_line("db", LINE);
        assert_eq!((line.level, line.unix_time), (Some(LogLevel::Info), Some(1_798_131_319)));
        assert_eq!(line.message, "login by key accepted login=hyuna account_id=4");
        assert_eq!((line.field("login"), line.field("account_id"), line.field("log")), (Some("hyuna"), Some("4"), None));
    }

    #[test]
    fn other_lines_are_kept_as_text() {
        let line = parse_line("db", "thread 'main' panicked at src/main.rs:1:1:");
        assert_eq!((line.level, line.unix_time), (None, None));
        assert!(line.message.starts_with("thread 'main'"));
        assert_eq!(parse_lines("db", "\n\n  \na\n").len(), 1);
    }
}
