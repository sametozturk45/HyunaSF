//! The `section` ... `end` text layout shared by `cube.txt` and `blend.txt`: every line between the two words is a
//! key followed by whitespace separated fields. `#` starts a comment line.
//!
//! The Rust server reads neither file yet, so this reader only splits the text; the readers built on it
//! ([`super::cube_recipes`], [`super::blend_table`]) keep the numbers as the files wrote them.

use super::group_text::{FormatProblem, split_fields};

/// One `key fields...` line of a section.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SectionLine {
    /// 1-based line number.
    pub line: usize,
    /// The key in lower case.
    pub key: String,
    pub fields: Vec<String>,
}

/// One `section` ... `end` block.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Section {
    /// 1-based line number of the `section` line.
    pub line: usize,
    pub lines: Vec<SectionLine>,
}

/// The sections of a file in file order and what could not be read.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct SectionText {
    pub sections: Vec<Section>,
    pub problems: Vec<FormatProblem>,
}

/// Reads the sections of `text`.
pub fn parse_section_text(text: &str) -> SectionText {
    let mut result = SectionText::default();
    let mut current: Option<Section> = None;
    for (line_index, raw_line) in text.lines().enumerate() {
        let line_number = line_index + 1;
        let line = raw_line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let mut fields = split_fields(line);
        let key = fields.remove(0).to_lowercase();
        match (key.as_str(), current.as_mut()) {
            ("section", None) => current = Some(Section { line: line_number, lines: Vec::new() }),
            ("section", Some(open)) => {
                result.problems.push(FormatProblem { line: open.line, message: "section 'end' ile kapatılmamış".into() });
                current = Some(Section { line: line_number, lines: Vec::new() });
            }
            ("end", Some(_)) => result.sections.extend(current.take()),
            (_, Some(open)) => open.lines.push(SectionLine { line: line_number, key, fields }),
            (_, None) => result.problems.push(FormatProblem { line: line_number, message: "satır bir section içinde değil".into() }),
        }
    }
    if let Some(open) = current {
        result.problems.push(FormatProblem { line: open.line, message: "section 'end' ile kapatılmamış".into() });
    }
    result
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sections_are_split_into_keyed_lines() {
        let parsed = parse_section_text("#comment\r\nsection\t\t\r\nNPC\t9475\r\nitem\t30016\t5\r\nend\r\n\r\nsection\r\ngold 5\r\nend\r\n");
        assert!(parsed.problems.is_empty());
        assert_eq!(parsed.sections.len(), 2);
        assert_eq!(parsed.sections[0].line, 2);
        assert_eq!(parsed.sections[0].lines[0], SectionLine { line: 3, key: "npc".into(), fields: vec!["9475".into()] });
        assert_eq!(parsed.sections[0].lines[1].fields, ["30016", "5"]);
    }

    #[test]
    fn unclosed_and_stray_lines_are_problems() {
        let parsed = parse_section_text("stray 1\nsection\nnpc 1\nsection\nnpc 2\n");
        assert!(parsed.sections.is_empty());
        assert_eq!(parsed.problems.iter().map(|problem| problem.line).collect::<Vec<_>>(), [1, 2, 4]);
    }
}
