//! Unit tests of `src/client/ui/src/view.rs`; compiled into that module as its `tests` child.

use super::*;
use crate::paint::PaintContent;

/// Every character is half as wide as the letters are high; every picture is 32 x 32.
pub(crate) struct FixedSizes;

impl ContentMeasurer for FixedSizes {
    fn text_size(&self, text: &str, size_pixels: f32) -> [f32; 2] {
        [text.chars().count() as f32 * size_pixels * 0.5, size_pixels]
    }

    fn picture_size(&self, _path: &str) -> Option<[f32; 2]> {
        Some([32.0, 32.0])
    }
}

pub(crate) const SURFACE: InterfaceSurface = InterfaceSurface { viewport_size: [800.0, 600.0], scale: 2.0 };

pub(crate) fn view_of(structure_source: &str, style_source: &str) -> ScreenView {
    let mut view = ScreenView::new(Structure::parse(structure_source).unwrap(), StyleSheet::parse(style_source).unwrap());
    view.layout(SURFACE, &FixedSizes);
    view
}

const STRUCTURE: &str = "window#inventory { panel#board { text#title \"@INVENTORY_TITLE\" button#close { text \"x\" tooltip#close-hint \"@UI_CLOSE\" } slots#bag { tooltip#item-hint } image#glow panel#secret { button#hidden-button } } }";
const STYLE: &str = "* { position: absolute; }\n#inventory { left: 100; top: 50; width: 176; height: 200; }\n#board { left: 0; top: 0; width: 176; height: 200; }\n#close { right: 4; top: 4; width: 16; height: 16; }\n#close:hover { width: 18; }\n#bag { left: 8; top: 40; columns: 5; rows: 2; cell-size: 32; }\n#glow { left: 0; top: 0; width: 176; height: 200; pointer: none; }\n#secret { display: none; left: 0; top: 0; width: 176; height: 200; }\n#hidden-button { left: 0; top: 0; width: 176; height: 200; }";

#[test]
fn the_topmost_shown_part_is_hit_and_slot_parts_tell_the_cell() {
    let view = view_of(STRUCTURE, STYLE);
    let id_at = |point: [f32; 2]| view.hit_test(point).map(|target| (view.id_of(target.element).unwrap_or("?"), target.cell));
    assert_eq!(id_at([199.0, 300.0]), None);
    assert_eq!(id_at([201.0, 150.0]), Some(("board", None)));
    // The close button is 16 theme pixels wide at the board's right edge; its label lies on it.
    assert_eq!(id_at([200.0 + 352.0 - 20.0, 120.0]), Some(("close", None)));
    // The bag starts at (216, 180); cells are 64 physical pixels.
    assert_eq!(id_at([216.0 + 64.0 + 1.0, 180.0 + 64.0 + 1.0]), Some(("bag", Some(6))));
}

#[test]
fn what_the_logic_and_the_pointer_change_shows_in_styles_and_revision() {
    let mut view = view_of(STRUCTURE, STYLE);
    let close = view.structure().find("close").unwrap();
    let revision = view.revision();
    view.layout(SURFACE, &FixedSizes);
    view.set_text("title", "@INVENTORY_TITLE");
    view.set_selected("close", false);
    view.set_text("no-such-part", "ignored");
    assert_eq!(view.revision(), revision, "nothing changed");
    view.set_hovered(view.hit_test([200.0 + 352.0 - 20.0, 120.0]));
    view.layout(SURFACE, &FixedSizes);
    assert_eq!(view.rectangle(close).width, 36.0, "the hover rule applies");
    assert!(view.revision() > revision);
    view.translate_texts(&|key| (key == "INVENTORY_TITLE").then(|| "Envanter".to_owned()));
    view.layout(SURFACE, &FixedSizes);
    let texts: Vec<String> = view.paint(&FixedSizes).into_iter().filter_map(|command| if let PaintContent::Text { text, .. } = command.content { Some(text) } else { None }).collect();
    assert_eq!(texts, ["Envanter", "x"], "the unknown key of the tooltip stays, and tooltips are not drawn in place");
}

#[test]
fn dragging_moves_every_part_and_survives_a_new_layout() {
    let mut view = view_of(STRUCTURE, STYLE);
    let board = view.structure().find("board").unwrap();
    view.set_offset([10.0, -5.0]);
    assert_eq!((view.rectangle(board).left, view.rectangle(board).top), (220.0, 90.0));
    view.set_text("title", "Envanter");
    view.layout(SURFACE, &FixedSizes);
    assert_eq!((view.rectangle(board).left, view.rectangle(board).top), (220.0, 90.0));
    assert_eq!(view.hit_test([201.0, 101.0]), None);
}

#[test]
fn the_logic_can_take_a_part_away_and_bring_it_back() {
    let mut view = view_of(STRUCTURE, STYLE);
    let (close, on_close) = (view.structure().find("close").unwrap(), [200.0 + 352.0 - 20.0, 120.0]);
    view.set_hidden("board", true);
    view.layout(SURFACE, &FixedSizes);
    // Only the window itself is left there, and it has no look of its own.
    assert!(view.paint(&FixedSizes).is_empty());
    assert_eq!(view.hit_test(on_close).map(|target| target.element), view.structure().find("inventory"));
    view.set_hidden("board", false);
    view.layout(SURFACE, &FixedSizes);
    assert_eq!(view.hit_test(on_close).map(|target| target.element), Some(close));
}

#[test]
fn the_tooltip_of_the_nearest_part_is_shown_with_the_items_text_over_an_item() {
    let mut view = view_of(STRUCTURE, STYLE);
    view.set_slot_items("bag", vec![SlotItem { height_cells: 2, tooltip: TooltipLine::lines_of("Kılıç"), ..SlotItem::new(1, "sword.tga") }]);
    let text_of = |commands: Vec<PaintCommand>| commands.into_iter().find_map(|command| if let PaintContent::Text { text, .. } = command.content { Some(text) } else { None });
    let mut tooltip_at = |point: [f32; 2]| {
        view.set_hovered(view.hit_test(point));
        view.layout(SURFACE, &FixedSizes);
        text_of(view.paint_tooltip(point, &FixedSizes))
    };
    assert_eq!(tooltip_at([200.0 + 352.0 - 20.0, 120.0]).as_deref(), Some("@UI_CLOSE"));
    assert_eq!(tooltip_at([201.0, 101.0]), None, "the board has no tooltip");
    // The lower cell of the sword, then an empty cell.
    assert_eq!(tooltip_at([216.0 + 64.0 + 1.0, 180.0 + 64.0 + 1.0]).as_deref(), Some("Kılıç"));
    assert_eq!(tooltip_at([216.0 + 1.0, 180.0 + 1.0]), None);
}

#[test]
fn a_class_given_by_the_logic_is_styled_like_one_of_the_structure_file() {
    let mut view = view_of("window#sheet { image#face }", "* { position: absolute; } #face { left: 10; width: 20; height: 20; } #face.moved { left: 50; }");
    // Theme pixels come out doubled: the scale of the surface is 2.
    let face = view.structure().find("face").unwrap();
    view.layout(SURFACE, &FixedSizes);
    assert_eq!((view.rectangle(face).left, view.has_class("face", "moved")), (20.0, false));
    let revision = view.revision();
    view.set_class("face", "moved", true);
    view.set_class("face", "moved", true);
    assert_eq!(view.revision(), revision + 1, "giving the class a second time changes nothing");
    view.layout(SURFACE, &FixedSizes);
    assert_eq!((view.rectangle(face).left, view.has_class("face", "moved")), (100.0, true));
    view.set_class("face", "moved", false);
    view.set_class("nowhere", "moved", true);
    view.layout(SURFACE, &FixedSizes);
    assert_eq!((view.rectangle(face).left, view.has_class("face", "moved")), (20.0, false));
}

#[test]
fn a_part_sticking_out_of_its_parent_is_not_met_there() {
    // The box reaches 40 below the page it is in, over the button that follows the page.
    let structure = "window#sheet { panel#page { panel#box } button#below }";
    let style = "* { position: absolute; } #sheet { left: 0; top: 0; width: 10; height: 10; } #page { left: 0; top: 0; width: 100; height: 50; } #box { left: 0; top: 30; width: 100; height: 60; } #below { left: 0; top: 50; width: 100; height: 40; }";
    let view = view_of(structure, style);
    let met_at = |point: [f32; 2]| view.hit_test(point).and_then(|target| view.id_of(target.element));
    // The scale of the surface is 2: the page ends at 100, the box at 180.
    assert_eq!(met_at([20.0, 80.0]), Some("box"), "inside the page the box is on top");
    assert_eq!(met_at([20.0, 140.0]), Some("below"), "below the page the box is out of reach");
    // The root only places the screen: its parts are met outside its own size too.
    assert_eq!(met_at([150.0, 20.0]), Some("page"));
}

#[test]
fn a_part_the_logic_says_is_not_full_keeps_that_share_of_its_size() {
    let mut view = view_of("panel#track { panel#across panel#upward panel#plain }", "* { position: absolute; left: 10; top: 20; width: 100; height: 40; }\n#upward { fill-axis: vertical; }");
    let place = |view: &ScreenView, id: &str| view.rectangle(view.structure().find(id).unwrap());
    let full = place(&view, "across");
    view.set_filled_share("across", 0.25);
    view.set_filled_share("upward", 0.25);
    view.layout(SURFACE, &FixedSizes);
    // Across: the left end stays. Upward: the bottom end stays. Nobody else changes.
    assert_eq!(place(&view, "across"), LayoutRectangle { width: full.width * 0.25, ..full });
    assert_eq!(place(&view, "upward"), LayoutRectangle { top: full.top + full.height * 0.75, height: full.height * 0.25, ..full });
    assert_eq!((place(&view, "plain"), place(&view, "track").width), (full, full.width));
    // Shares outside of empty and full are empty and full; a part the screen does not have is ignored.
    view.set_filled_share("across", 7.0);
    view.set_filled_share("upward", f32::NAN);
    view.set_filled_share("nobody", 0.5);
    view.layout(SURFACE, &FixedSizes);
    assert_eq!((place(&view, "across"), place(&view, "upward").height), (full, 0.0));
}

#[test]
fn a_part_takes_the_size_of_what_the_program_draws_in_it_where_its_style_is_silent() {
    let mut view = view_of("window#map { panel#picture panel#fixed }", "#map { position: absolute; left: 10; top: 20; padding: 5; }\n#fixed { width: 40; height: 30; }\n#picture { height: auto; }");
    let (map, picture, fixed) = (view.structure().find("map").unwrap(), view.structure().find("picture").unwrap(), view.structure().find("fixed").unwrap());
    assert_eq!(view.rectangle(picture).width, 0.0, "nothing to draw yet");
    view.set_content_size("picture", Some([171.0, 214.0]));
    view.set_content_size("fixed", Some([500.0, 500.0]));
    view.layout(SURFACE, &FixedSizes);
    assert_eq!((view.rectangle(picture).width, view.rectangle(picture).height), (342.0, 428.0), "theme pixels at scale 2");
    assert_eq!((view.rectangle(fixed).width, view.rectangle(fixed).height), (80.0, 60.0), "the style's own size wins");
    assert_eq!(view.rectangle(map).height, 428.0 + 20.0, "what holds the part grows around it");
    let revision = view.revision();
    view.set_content_size("picture", Some([171.0, 214.0]));
    view.set_content_size("no-such-part", Some([1.0, 1.0]));
    assert_eq!(view.revision(), revision, "nothing changed");
    view.set_content_size("picture", None);
    view.layout(SURFACE, &FixedSizes);
    assert_eq!(view.rectangle(picture).width, 0.0);
}

#[test]
fn a_point_inside_a_part_is_told_from_the_parts_corner_in_theme_pixels() {
    let view = view_of(STRUCTURE, STYLE);
    // The board starts at (200, 100) on the surface and is 352 x 400 physical pixels.
    assert_eq!(view.point_inside("board", [200.0, 100.0]), Some([0.0, 0.0]));
    assert_eq!(view.point_inside("board", [300.0, 150.0]), Some([50.0, 25.0]));
    assert_eq!((view.point_inside("board", [199.0, 150.0]), view.point_inside("board", [552.0, 150.0])), (None, None));
    assert_eq!((view.point_inside("hidden-button", [300.0, 150.0]), view.point_inside("no-such-part", [300.0, 150.0])), (None, None));
}
