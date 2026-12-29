//! Breaking a text into lines that fit a width (style `text-wrap: wrap`). Pure: the letters are measured by whoever
//! asks ([`ContentMeasurer`]).
//!
//! A line is broken at the last blank that fits, which then belongs to no line; a word that is wider than a whole line is
//! broken between two of its letters. A written line break (`\n`) always begins a new line.

use std::ops::Range;

use crate::layout::ContentMeasurer;
use crate::style::ComputedStyle;

/// For a style that breaks texts into lines: how far apart the lines are in physical pixels, `None` when the style leaves
/// that to the letters. `None` altogether for a style that keeps a text on one line.
pub(crate) fn wrapping_line_height(style: &ComputedStyle, scale: f32) -> Option<Option<f32>> {
    (style.keyword("text-wrap") == Some("wrap")).then(|| style.number("line-height").map(|height| height * scale))
}

/// A text broken into lines.
pub(crate) struct WrappedText {
    /// The bytes of the text each line shows, with the line's width; never empty.
    pub lines: Vec<(Range<usize>, f32)>,
    /// From one line to the next, in physical pixels.
    pub line_height: f32,
}

impl WrappedText {
    /// Breaks `text` into lines of at most `width_limit`. Without `line_height` the lines are as far apart as the letters
    /// are high.
    pub fn new(text: &str, width_limit: f32, size_pixels: f32, line_height: Option<f32>, content_measurer: &dyn ContentMeasurer) -> Self {
        let width_of = |range: Range<usize>| if range.is_empty() { 0.0 } else { content_measurer.text_size(&text[range], size_pixels)[0] };
        let mut lines = Vec::new();
        let mut paragraph_start = 0;
        for paragraph in text.split('\n') {
            let paragraph_end = paragraph_start + paragraph.len();
            let mut start = paragraph_start;
            loop {
                let (end, next_start) = line_end(text, start..paragraph_end, width_limit, &width_of);
                lines.push((start..end, width_of(start..end)));
                match next_start {
                    Some(next_start) => start = next_start,
                    None => break,
                }
            }
            paragraph_start = paragraph_end + 1;
        }
        let line_height = line_height.unwrap_or_else(|| content_measurer.text_size("A", size_pixels)[1]);
        Self { lines, line_height }
    }

    /// Width of the widest line and height of all of them.
    pub fn size(&self) -> [f32; 2] {
        [self.lines.iter().fold(0.0, |widest, (_, width)| widest.max(*width)), self.lines.len() as f32 * self.line_height]
    }
}

/// Where the line that begins at the start of `range` ends, and where the next one begins; `None` when the rest of the
/// range fits.
fn line_end(text: &str, range: Range<usize>, width_limit: f32, width_of: &dyn Fn(Range<usize>) -> f32) -> (usize, Option<usize>) {
    if width_of(range.clone()) <= width_limit {
        return (range.end, None);
    }
    // The places behind each letter; the widths up to them only grow, so the last one that fits is found by halving.
    let letter_ends: Vec<usize> = text[range.clone()].char_indices().map(|(position, letter)| range.start + position + letter.len_utf8()).collect();
    let fitting = letter_ends.partition_point(|end| width_of(range.start..*end) <= width_limit);
    // At least one letter stands on every line, however narrow it is.
    let hard_end = letter_ends[fitting.max(1) - 1];
    if hard_end == range.end {
        return (range.end, None);
    }
    // The blank a line is broken at may be the letter that no longer fits.
    let searched_end = hard_end + usize::from(text.as_bytes()[hard_end] == b' ');
    match text[range.start..searched_end].rfind(' ') {
        // A blank right at the start would leave an empty line.
        Some(blank) if blank > 0 => (range.start + blank, Some(range.start + blank + 1)),
        _ => (hard_end, Some(hard_end)),
    }
}

#[cfg(test)]
#[path = "../../../../tests/unit/client/ui/text_wrap.rs"]
mod tests;
