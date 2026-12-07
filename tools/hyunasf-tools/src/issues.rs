//! Findings of the checking commands (`quest-inspect check`, `proto validate`) and their shared report.
//!
//! Every checker returns a list of [`Issue`]s; [`IssueReport`] counts them, hides the info level unless asked, prints
//! them as a table and tells the command whether to exit with the "problems found" code.

use std::io::{self, Write};

use serde::Serialize;

use crate::commands::CommandOutcome;
use crate::output::{Report, TextTable};

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Severity {
    /// The server crashes, rejects or never uses something.
    Error,
    /// Probably a mistake, but harmless at run time.
    Warning,
    /// Worth knowing.
    Info,
}

impl Severity {
    /// Turkish label for text output.
    pub fn label(self) -> &'static str {
        match self {
            Self::Error => "hata",
            Self::Warning => "uyarı",
            Self::Info => "bilgi",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Issue {
    pub severity: Severity,
    /// Where: a path, `file:line`, ...
    pub location: String,
    pub message: String,
}

impl Issue {
    pub fn new(severity: Severity, location: impl Into<String>, message: impl Into<String>) -> Self {
        Self { severity, location: location.into(), message: message.into() }
    }
}

/// Sorts by severity, then location (numbers inside locations compare as numbers: `x:9` before `x:10`).
pub fn sort_issues(issues: &mut [Issue]) {
    issues.sort_by(|left, right| left.severity.cmp(&right.severity).then_with(|| natural_key(&left.location).cmp(&natural_key(&right.location))));
}

/// Splits text into runs of digits (compared as numbers) and other text.
fn natural_key(text: &str) -> Vec<(String, u64)> {
    let mut key = Vec::new();
    let mut rest = text;
    while !rest.is_empty() {
        let digits_at = rest.find(|character: char| character.is_ascii_digit()).unwrap_or(rest.len());
        let (prefix, after) = rest.split_at(digits_at);
        let digits_end = after.find(|character: char| !character.is_ascii_digit()).unwrap_or(after.len());
        let (digits, remainder) = after.split_at(digits_end);
        key.push((prefix.to_string(), digits.parse().unwrap_or(0)));
        rest = remainder;
    }
    key
}

/// Counts plus the issues to show.
#[derive(Debug, Serialize)]
pub struct IssueReport {
    pub errors: usize,
    pub warnings: usize,
    pub infos: usize,
    pub issues: Vec<Issue>,
}

impl IssueReport {
    /// Counts every issue; info level issues are only kept when `include_info` is set.
    pub fn new(mut issues: Vec<Issue>, include_info: bool) -> Self {
        let count = |severity| issues.iter().filter(|issue| issue.severity == severity).count();
        let (errors, warnings, infos) = (count(Severity::Error), count(Severity::Warning), count(Severity::Info));
        if !include_info {
            issues.retain(|issue| issue.severity != Severity::Info);
        }
        sort_issues(&mut issues);
        Self { errors, warnings, infos, issues }
    }

    /// Exit with the "problems found" code when there is an error.
    pub fn outcome(&self) -> CommandOutcome {
        if self.errors > 0 { CommandOutcome::ProblemsFound } else { CommandOutcome::Success }
    }
}

impl Report for IssueReport {
    fn write_text(&self, output: &mut dyn Write) -> io::Result<()> {
        if !self.issues.is_empty() {
            let mut table = TextTable::new(["seviye", "konum", "açıklama"]);
            for issue in &self.issues {
                table.add_row([issue.severity.label().to_string(), issue.location.clone(), issue.message.clone()]);
            }
            table.write_to(output)?;
            writeln!(output)?;
        }
        writeln!(output, "{} hata, {} uyarı, {} bilgi", self.errors, self.warnings, self.infos)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn report_counts_and_hides_info() {
        let issues = vec![
            Issue::new(Severity::Info, "a", "i"),
            Issue::new(Severity::Warning, "file:10", "w"),
            Issue::new(Severity::Error, "z", "e"),
            Issue::new(Severity::Warning, "file:9", "w"),
        ];
        let report = IssueReport::new(issues.clone(), false);
        assert_eq!((report.errors, report.warnings, report.infos), (1, 2, 1));
        let locations: Vec<&str> = report.issues.iter().map(|issue| issue.location.as_str()).collect();
        assert_eq!(locations, ["z", "file:9", "file:10"]);
        assert_eq!(report.outcome(), CommandOutcome::ProblemsFound);
        assert_eq!(IssueReport::new(issues, true).issues.len(), 4);
        assert_eq!(IssueReport::new(vec![], false).outcome(), CommandOutcome::Success);
    }
}
