//! Unit tests of `src/client/ui/src/layout.rs`; compiled into that module as its `tests` child.

use super::*;
use crate::stylesheet::StyleSheet;

/// Every character is 6 pixels wide per 12 pixels of letter height; a line is as high as its letters. Every
/// picture but "missing" is 156 x 188.
struct FixedWidthText;

impl ContentMeasurer for FixedWidthText {
    fn text_size(&self, text: &str, size_pixels: f32) -> [f32; 2] {
        [text.chars().count() as f32 * size_pixels * 0.5, size_pixels]
    }

    fn picture_size(&self, path: &str) -> Option<[f32; 2]> {
        (path != "missing").then_some([156.0, 188.0])
    }
}

fn layout_of(structure_source: &str, style_source: &str, viewport_size: [f32; 2], scale: f32) -> (Structure, Vec<LayoutRectangle>) {
    let structure = Structure::parse(structure_source).unwrap();
    let styles = StyleSheet::parse(style_source).unwrap().computed_styles(&structure, &[]);
    let rectangles = compute_layout(&structure, &styles, &structure.texts(), viewport_size, scale, &FixedWidthText);
    (structure, rectangles)
}

fn rectangle(left: f32, top: f32, width: f32, height: f32) -> LayoutRectangle {
    LayoutRectangle { left, top, width, height }
}

#[test]
fn absolute_parts_sit_where_the_theme_says_from_any_edge() {
    let (structure, rectangles) = layout_of(
        "window#inventory { image#base { slot#weapon } text#money \"123\" }",
        "* { position: absolute; }\n#inventory { right: 200; bottom: 37; width: 176; height: 565; }\n#base { left: 10; top: 33; width: 156; height: 188; }\n#weapon { left: 3; top: 3; width: 32; height: 96; }\n#money { right: 8; bottom: 8; }",
        [1024.0, 768.0],
        1.0,
    );
    let at = |id: &str| rectangles[structure.find(id).unwrap().index()];
    assert_eq!(at("inventory"), rectangle(648.0, 166.0, 176.0, 565.0));
    assert_eq!(at("base"), rectangle(658.0, 199.0, 156.0, 188.0));
    assert_eq!(at("weapon"), rectangle(661.0, 202.0, 32.0, 96.0));
    // The text is as large as its letters: three characters at the default size.
    assert_eq!(at("money"), rectangle(648.0 + 176.0 - 8.0 - 18.0, 166.0 + 565.0 - 8.0 - 12.0, 18.0, 12.0));
}

#[test]
fn the_interface_scale_multiplies_lengths_but_not_shares() {
    let (structure, rectangles) = layout_of(
        "window#inventory { text#title \"ab\" }",
        "* { position: absolute; }\n#inventory { left: 10; top: 20; width: 50%; height: 100; }\n#title { left: 4; top: 4; font-size: 10; }",
        [800.0, 600.0],
        2.0,
    );
    assert_eq!(rectangles[structure.find("inventory").unwrap().index()], rectangle(20.0, 40.0, 400.0, 200.0));
    assert_eq!(rectangles[structure.find("title").unwrap().index()], rectangle(28.0, 48.0, 20.0, 20.0));
}

#[test]
fn a_picture_sizes_its_part_unless_the_style_does() {
    let (structure, rectangles) = layout_of(
        "image#base image#wide image#gone",
        "* { position: absolute; left: 10; top: 10; }\n#base { image: \"base.sub\"; }\n#wide { image: \"base.sub\"; width: 300; }\n#gone { image: \"missing\"; }",
        [800.0, 600.0],
        2.0,
    );
    let at = |id: &str| rectangles[structure.find(id).unwrap().index()];
    assert_eq!(at("base"), rectangle(20.0, 20.0, 312.0, 376.0));
    assert_eq!(at("wide"), rectangle(20.0, 20.0, 600.0, 376.0));
    assert_eq!(at("gone"), rectangle(20.0, 20.0, 0.0, 0.0));
}

#[test]
fn flowing_parts_are_arranged_by_their_parent() {
    let (structure, rectangles) = layout_of(
        "panel#bar { button#first button#second button#third }  panel#column { text#top \"abcd\" panel#rest }  panel#grid { slot#one slot#two slot#three }  panel#hidden { slot#unseen }",
        "#bar { position: absolute; left: 0; top: 0; width: 200; height: 40; padding: 5 10; gap: 10; align: center; justify: end; }\nbutton { width: 30; height: 20; }\n#second { align-self: start; }\n#column { position: absolute; left: 0; top: 100; width: 100; height: 100; direction: column; }\n#rest { grow: 1; }\n#grid { position: absolute; left: 300; top: 0; width: 64; display: grid; columns: 2; gap: 2 4; }\nslot { height: 30; }\n#hidden { display: none; }\n#unseen { width: 10; height: 10; }",
        [800.0, 600.0],
        1.0,
    );
    let at = |id: &str| rectangles[structure.find(id).unwrap().index()];
    // Three 30 pixel buttons and two 10 pixel gaps end at the right padding edge (190).
    assert_eq!(at("first"), rectangle(80.0, 10.0, 30.0, 20.0));
    assert_eq!(at("second"), rectangle(120.0, 5.0, 30.0, 20.0));
    assert_eq!(at("third"), rectangle(160.0, 10.0, 30.0, 20.0));
    // A column: the text takes its line, the rest grows into what is left; both stretch across.
    assert_eq!(at("top"), rectangle(0.0, 100.0, 100.0, 12.0));
    assert_eq!(at("rest"), rectangle(0.0, 112.0, 100.0, 88.0));
    // Two columns share 64 pixels minus a 4 pixel column gap; rows are 2 pixels apart.
    assert_eq!(at("one"), rectangle(300.0, 0.0, 30.0, 30.0));
    assert_eq!(at("two"), rectangle(334.0, 0.0, 30.0, 30.0));
    assert_eq!(at("three"), rectangle(300.0, 32.0, 30.0, 30.0));
    assert_eq!((at("hidden"), at("unseen")), (LayoutRectangle::default(), LayoutRectangle::default()));
}

#[test]
fn slot_parts_are_as_large_as_their_cells_and_tooltips_take_no_room() {
    let structure_source = "panel#row { slots#bag { tooltip#hint \"abcd\" } button#next }";
    let style_source = "#row { position: absolute; left: 0; top: 0; }\n#bag { columns: 5; rows: 9; cell-size: 32; image: \"cell.sub\"; }\n#hint { left: 500; top: 500; padding: 4 8; }\n#next { width: 10; height: 10; }";
    let (structure, rectangles) = layout_of(structure_source, style_source, [800.0, 600.0], 1.0);
    let at = |id: &str| rectangles[structure.find(id).unwrap().index()];
    assert_eq!(at("bag"), rectangle(0.0, 0.0, 160.0, 288.0));
    assert_eq!(at("next"), rectangle(160.0, 0.0, 10.0, 10.0));
    // Four characters and the padding around them; `left` / `top` do not move it.
    assert_eq!(at("hint"), rectangle(0.0, 0.0, 24.0 + 16.0, 12.0 + 8.0));
    let styles = StyleSheet::parse("#row { display: none; }").unwrap().computed_styles(&structure, &[]);
    assert_eq!(hidden_elements(&structure, &styles), [true, true, true, true]);
}

#[test]
fn a_part_that_is_not_shown_does_not_ask_for_its_picture() {
    /// Counts how often a picture's size is asked for.
    struct CountingPictures(std::cell::Cell<u32>);
    impl ContentMeasurer for CountingPictures {
        fn text_size(&self, _text: &str, size_pixels: f32) -> [f32; 2] {
            [0.0, size_pixels]
        }

        fn picture_size(&self, _path: &str) -> Option<[f32; 2]> {
            self.0.set(self.0.get() + 1);
            Some([10.0, 10.0])
        }
    }
    let structure = Structure::parse("image#shown image#gone").unwrap();
    let styles = StyleSheet::parse("#shown { image: \"shown.sub\"; }\n#gone { image: \"gone.sub\"; display: none; }").unwrap().computed_styles(&structure, &[]);
    let pictures = CountingPictures(std::cell::Cell::new(0));
    let rectangles = compute_layout(&structure, &styles, &structure.texts(), [800.0, 600.0], 1.0, &pictures);
    assert_eq!((pictures.0.get(), rectangles[structure.find("shown").unwrap().index()].width), (1, 10.0));
}
