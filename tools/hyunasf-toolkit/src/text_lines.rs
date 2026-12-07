//! A text split into lines once, so a window can draw only the lines that are on screen (command output can be tens of
//! thousands of lines long). Pure.

/// A text and the byte offset every line starts at.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct TextLines {
    text: String,
    line_starts: Vec<usize>,
}

impl TextLines {
    pub fn new(text: String) -> Self {
        let mut line_starts: Vec<usize> = std::iter::once(0).chain(text.match_indices('\n').map(|(position, _)| position + 1)).collect();
        // A final line break ends the last line; it does not start an empty one.
        if line_starts.last() == Some(&text.len()) {
            line_starts.pop();
        }
        Self { text, line_starts }
    }

    /// The whole text (for copying).
    pub fn text(&self) -> &str {
        &self.text
    }

    pub fn is_empty(&self) -> bool {
        self.text.is_empty()
    }

    pub fn line_count(&self) -> usize {
        self.line_starts.len()
    }

    /// Line `index` without its line break; empty when out of range.
    pub fn line(&self, index: usize) -> &str {
        let Some(start) = self.line_starts.get(index).copied() else { return "" };
        let end = self.line_starts.get(index + 1).copied().unwrap_or(self.text.len());
        self.text[start..end].trim_end_matches(['\n', '\r'])
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lines_are_indexed() {
        let lines = TextLines::new("ilk\nikinci satır\r\n\nson\n".to_string());
        assert_eq!(lines.line_count(), 4);
        assert_eq!((lines.line(0), lines.line(1), lines.line(2), lines.line(3)), ("ilk", "ikinci satır", "", "son"));
        assert_eq!(lines.line(4), "");
        assert_eq!(lines.text(), "ilk\nikinci satır\r\n\nson\n");
    }

    #[test]
    fn text_without_a_final_line_break_keeps_its_last_line() {
        let lines = TextLines::new("a\nb".to_string());
        assert_eq!((lines.line_count(), lines.line(1)), (2, "b"));
    }

    #[test]
    fn empty_text_has_no_lines() {
        let lines = TextLines::new(String::new());
        assert!(lines.is_empty());
        assert_eq!(lines.line_count(), 0);
        assert_eq!(lines.line(0), "");
    }
}
