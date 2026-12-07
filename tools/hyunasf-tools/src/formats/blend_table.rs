//! Reader for `blend.txt` (items whose bonus is chosen from a list of values and durations).
//!
//! The Rust server has no counterpart yet (see `docs/progress/tools-requests.md`): the lists are kept as written and
//! nothing here says how the server picks from them.
//!
//! ```text
//! section
//!     item_vnum       <item vnum>
//!     apply_type      <apply name>
//!     apply_value     <number> ...
//!     apply_duration  <number> ...
//! end
//! ```

use serde::Serialize;

use super::group_text::FormatProblem;
use super::section_text::parse_section_text;

/// One `section` of the file.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct BlendEntry {
    /// 1-based line number of the `section` line.
    pub line: usize,
    pub item_vnum: u32,
    /// The apply name as written (`CRITICAL_PCT`).
    pub apply_type: String,
    /// File values of the `apply_value` line.
    pub apply_values: Vec<i64>,
    /// File values of the `apply_duration` line.
    pub apply_durations: Vec<i64>,
}

/// The entries in file order and what could not be read.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct BlendFile {
    pub entries: Vec<BlendEntry>,
    pub problems: Vec<FormatProblem>,
}

/// Reads the file.
pub fn parse_blend_table(text: &str) -> BlendFile {
    let parsed = parse_section_text(text);
    let mut file = BlendFile { entries: Vec::new(), problems: parsed.problems };
    for section in &parsed.sections {
        let fields_of = |key: &str| section.lines.iter().find(|line| line.key == key).map(|line| line.fields.as_slice());
        let numbers_of = |key: &str| fields_of(key).unwrap_or_default().iter().filter_map(|field| field.parse::<i64>().ok()).collect::<Vec<_>>();
        let Some(item_vnum) = fields_of("item_vnum").and_then(|fields| fields.first()).and_then(|field| field.parse::<u32>().ok()) else {
            file.problems.push(FormatProblem { line: section.line, message: "section'ın item_vnum satırı yok ya da sayı değil".into() });
            continue;
        };
        file.entries.push(BlendEntry {
            line: section.line,
            item_vnum,
            apply_type: fields_of("apply_type").and_then(|fields| fields.first()).cloned().unwrap_or_default(),
            apply_values: numbers_of("apply_value"),
            apply_durations: numbers_of("apply_duration"),
        });
    }
    file
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn entries_keep_the_lists_as_written() {
        let text = "#\u{c0}\u{fb}\t\t\r\nsection\t\t\t\r\n\titem_vnum\t50821\t\t\r\n\tapply_type\tCRITICAL_PCT\t\r\n\tapply_value\t8\t10\t12\t15\t20\r\n\tapply_duration\t60\t120\t180\t300\t600\r\nend\t\t\r\nsection\nend\n";
        let file = parse_blend_table(text);
        assert_eq!(file.entries, [BlendEntry { line: 2, item_vnum: 50821, apply_type: "CRITICAL_PCT".into(), apply_values: vec![8, 10, 12, 15, 20], apply_durations: vec![60, 120, 180, 300, 600] }]);
        assert_eq!(file.problems.len(), 1);
        assert_eq!(file.problems[0].line, 8);
    }
}
