//! Unit tests of `src/client/ui/src/text_wrap.rs`; compiled into that module as its `tests` child.

use super::*;
use crate::paint::PaintContent;
use crate::view::tests::view_of;
use crate::view::{InterfaceSurface, TextEditKey};

/// Every letter is ten pixels wide and as high as the text's size.
struct TenPixelLetters;

impl ContentMeasurer for TenPixelLetters {
    fn text_size(&self, text: &str, size_pixels: f32) -> [f32; 2] {
        [text.chars().count() as f32 * 10.0, size_pixels]
    }

    fn picture_size(&self, _path: &str) -> Option<[f32; 2]> {
        None
    }
}

fn lines(text: &str, width_limit: f32) -> Vec<&str> {
    WrappedText::new(text, width_limit, 12.0, None, &TenPixelLetters).lines.into_iter().map(|(line, _)| &text[line]).collect()
}

#[test]
fn a_text_is_broken_at_the_last_blank_that_fits() {
    assert_eq!(lines("one two three", 80.0), ["one two", "three"]);
    assert_eq!(lines("one two three", 70.0), ["one two", "three"], "the blank itself needs no room");
    assert_eq!(lines("one two three", 69.0), ["one", "two", "three"]);
    assert_eq!(lines("one two three", 130.0), ["one two three"]);
    assert_eq!(lines("", 50.0), [""]);
}

#[test]
fn a_word_wider_than_a_line_is_broken_between_letters() {
    assert_eq!(lines("çöğüşıİ no", 30.0), ["çöğ", "üşı", "İ", "no"]);
    assert_eq!(lines("abc", 0.0), ["a", "b", "c"], "a letter stands on every line, however narrow it is");
}

#[test]
fn a_written_line_break_begins_a_new_line() {
    assert_eq!(lines("one\n\ntwo", 100.0), ["one", "", "two"]);
}

#[test]
fn the_size_counts_every_line() {
    let wrapped = WrappedText::new("one two three", 80.0, 12.0, Some(15.0), &TenPixelLetters);
    assert_eq!(wrapped.size(), [70.0, 30.0]);
    assert_eq!(WrappedText::new("one two three", 80.0, 12.0, None, &TenPixelLetters).size(), [70.0, 24.0]);
}

const SURFACE: InterfaceSurface = InterfaceSurface { viewport_size: [800.0, 600.0], scale: 1.0 };

fn shown_texts(view: &crate::ScreenView) -> Vec<(String, f32, f32)> {
    view.paint(&TenPixelLetters).into_iter().filter_map(|step| if let PaintContent::Text { text, .. } = step.content { Some((text, step.rectangle.left, step.rectangle.top)) } else { None }).collect()
}

#[test]
fn a_part_grows_with_the_lines_of_its_text_and_draws_each() {
    let mut view = view_of("panel#box { text#words \"one two three\" text#after \"end\" }", "#box { width: 80; direction: column; } #words { text-wrap: wrap; line-height: 15; }");
    view.layout(SURFACE, &TenPixelLetters);
    let after = view.structure().find("after").unwrap();
    assert_eq!(view.rectangle(after).top, 30.0);
    assert_eq!(shown_texts(&view), [("one two".to_owned(), 0.0, 0.0), ("three".to_owned(), 0.0, 15.0), ("end".to_owned(), 0.0, 30.0)]);
}

#[test]
fn lines_are_placed_one_by_one_across_and_together_down() {
    let mut view = view_of("text#words \"one two three\"", "#words { text-wrap: wrap; line-height: 20; width: 80; height: 60; text-align: end center; }");
    view.layout(SURFACE, &TenPixelLetters);
    assert_eq!(shown_texts(&view), [("one two".to_owned(), 10.0, 10.0), ("three".to_owned(), 30.0, 30.0)]);
}

#[test]
fn the_caret_stands_on_the_line_it_is_in() {
    let mut view = view_of("input#words \"one two three\"", "#words { text-wrap: wrap; line-height: 20; width: 80; height: 60; }");
    view.set_focused_input(view.structure().find("words"));
    let mut caret_place = |keys: &[TextEditKey]| {
        for key in keys {
            view.edit_text(*key);
        }
        view.layout(SURFACE, &TenPixelLetters);
        let caret = view.paint(&TenPixelLetters).into_iter().next_back().unwrap();
        assert!(matches!(caret.content, PaintContent::Fill { .. }));
        (caret.rectangle.left, caret.rectangle.top)
    };
    assert_eq!(caret_place(&[]), (50.0, 20.0), "behind \"three\"");
    assert_eq!(caret_place(&[TextEditKey::Left; 5]), (0.0, 20.0), "before \"three\"");
    assert_eq!(caret_place(&[TextEditKey::Left]), (70.0, 0.0), "before the blank of the break");
    assert_eq!(caret_place(&[TextEditKey::Home]), (0.0, 0.0));
}
