//! Printing results: every command builds a [`Report`] (plain data, serializable) and the chosen output format decides
//! how it is written (Strategy). [`OutputSink`] decides where it goes: the standard output (the command line program) or
//! memory (a program that embeds the commands). [`TextTable`] is the shared helper for column aligned text output.

use std::io::{self, Write};
use std::sync::{Arc, Mutex, PoisonError};

use anyhow::Result;
use serde::Serialize;

use crate::context::OutputFormat;

/// A command result that can be printed for people (text) or scripts (JSON, through `Serialize`).
pub trait Report: Serialize {
    /// Writes the human readable form.
    fn write_text(&self, output: &mut dyn Write) -> io::Result<()>;
}

/// Writes `report` in `format`.
pub fn write_report<R: Report>(report: &R, format: OutputFormat, output: &mut dyn Write) -> Result<()> {
    match format {
        OutputFormat::Text => report.write_text(output)?,
        OutputFormat::Json => {
            // As an I/O error, so a closed pipe is recognised as one.
            serde_json::to_writer_pretty(&mut *output, report).map_err(io::Error::from)?;
            writeln!(output)?;
        }
    }
    Ok(())
}

/// What an in-memory [`OutputSink`] collected from one command run.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct CapturedOutput {
    /// Every emitted report in its human readable form.
    pub text: Vec<u8>,
    /// Every emitted report as JSON.
    pub json: Vec<u8>,
    /// Content written as is, outside a report (`proto export` without `--output`).
    pub raw: Vec<u8>,
}

/// Where the output of a command goes.
#[derive(Debug, Clone, Default)]
pub enum OutputSink {
    /// The process' standard output, in the format the user chose (the command line program).
    #[default]
    StandardOutput,
    /// Memory. Reports are kept in both formats, so an embedding program gets the data and its text form from one run.
    Memory(Arc<Mutex<CapturedOutput>>),
}

impl OutputSink {
    /// A sink that keeps everything in memory; read it back with [`OutputSink::take_captured`].
    pub fn memory() -> Self {
        Self::Memory(Arc::default())
    }

    /// Writes `report`: to the standard output in `format`, or into memory in every format.
    pub fn write_report<R: Report>(&self, report: &R, format: OutputFormat) -> Result<()> {
        match self {
            Self::StandardOutput => {
                let mut output = io::stdout().lock();
                write_report(report, format, &mut output)?;
                output.flush()?;
            }
            Self::Memory(captured) => {
                let mut captured = captured.lock().unwrap_or_else(PoisonError::into_inner);
                write_report(report, OutputFormat::Text, &mut captured.text)?;
                write_report(report, OutputFormat::Json, &mut captured.json)?;
            }
        }
        Ok(())
    }

    /// Writes content that is not a report (an exported file's bytes) as is.
    pub fn write_raw(&self, content: &[u8]) -> Result<()> {
        match self {
            Self::StandardOutput => {
                let mut output = io::stdout().lock();
                output.write_all(content)?;
                output.flush()?;
            }
            Self::Memory(captured) => captured.lock().unwrap_or_else(PoisonError::into_inner).raw.extend_from_slice(content),
        }
        Ok(())
    }

    /// Takes what a memory sink collected so far (`None` for the standard output).
    pub fn take_captured(&self) -> Option<CapturedOutput> {
        match self {
            Self::StandardOutput => None,
            Self::Memory(captured) => Some(std::mem::take(&mut *captured.lock().unwrap_or_else(PoisonError::into_inner))),
        }
    }
}

/// A table whose columns are padded to the widest cell.
#[derive(Debug, Default)]
pub struct TextTable {
    headers: Vec<String>,
    rows: Vec<Vec<String>>,
}

impl TextTable {
    pub fn new<I, S>(headers: I) -> Self
    where
        I: IntoIterator<Item = S>,
        S: Into<String>,
    {
        Self { headers: headers.into_iter().map(Into::into).collect(), rows: Vec::new() }
    }

    /// Adds a row; missing cells are printed empty, extra cells are kept.
    pub fn add_row<I, S>(&mut self, cells: I)
    where
        I: IntoIterator<Item = S>,
        S: Into<String>,
    {
        self.rows.push(cells.into_iter().map(Into::into).collect());
    }

    pub fn is_empty(&self) -> bool {
        self.rows.is_empty()
    }

    /// Writes the header, a separator line and the rows. Trailing spaces are not written.
    pub fn write_to(&self, output: &mut dyn Write) -> io::Result<()> {
        let column_count = self.rows.iter().map(Vec::len).chain(std::iter::once(self.headers.len())).max().unwrap_or(0);
        let mut widths = vec![0usize; column_count];
        for row in std::iter::once(&self.headers).chain(&self.rows) {
            for (column, cell) in row.iter().enumerate() {
                widths[column] = widths[column].max(cell.chars().count());
            }
        }
        let separator: Vec<String> = widths.iter().map(|width| "-".repeat(*width)).collect();
        for row in std::iter::once(&self.headers).chain(std::iter::once(&separator)).chain(&self.rows) {
            let mut line = String::new();
            for (column, width) in widths.iter().enumerate() {
                let cell = row.get(column).map(String::as_str).unwrap_or("");
                if column > 0 {
                    line.push_str("  ");
                }
                line.push_str(cell);
                line.extend(std::iter::repeat_n(' ', width - cell.chars().count()));
            }
            writeln!(output, "{}", line.trim_end())?;
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[derive(Serialize)]
    struct Sample {
        value: u32,
    }

    impl Report for Sample {
        fn write_text(&self, output: &mut dyn Write) -> io::Result<()> {
            writeln!(output, "değer: {}", self.value)
        }
    }

    fn render(format: OutputFormat) -> String {
        let mut output = Vec::new();
        write_report(&Sample { value: 7 }, format, &mut output).unwrap();
        String::from_utf8(output).unwrap()
    }

    #[test]
    fn report_is_written_in_both_formats() {
        assert_eq!(render(OutputFormat::Text), "değer: 7\n");
        assert_eq!(render(OutputFormat::Json), "{\n  \"value\": 7\n}\n");
    }

    #[test]
    fn memory_sink_keeps_reports_in_both_formats_and_raw_content_apart() {
        let sink = OutputSink::memory();
        sink.write_report(&Sample { value: 7 }, OutputFormat::Text).unwrap();
        sink.write_raw(b"a,b\n").unwrap();
        let captured = sink.take_captured().unwrap();
        assert_eq!(captured.text, "değer: 7\n".as_bytes());
        assert_eq!(captured.json, b"{\n  \"value\": 7\n}\n");
        assert_eq!(captured.raw, b"a,b\n");
        assert_eq!(sink.take_captured(), Some(CapturedOutput::default()));
        assert_eq!(OutputSink::StandardOutput.take_captured(), None);
    }

    #[test]
    fn table_columns_are_aligned() {
        let mut table = TextTable::new(["ad", "sayı"]);
        table.add_row(["pc.getqf", "12"]);
        table.add_row(["say", "3"]);
        let mut output = Vec::new();
        table.write_to(&mut output).unwrap();
        assert_eq!(String::from_utf8(output).unwrap(), "ad        sayı\n--------  ----\npc.getqf  12\nsay       3\n");
    }
}
