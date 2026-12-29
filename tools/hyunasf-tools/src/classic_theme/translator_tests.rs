//! Unit tests of the screen translator, the theme files and the names table (ported from
//! `tools/client-ui/test_generate_classic_theme.py`).

use serde_json::{Value, json};

use super::*;
use crate::classic_theme::names::{NameTable, NameTableError, apply_screen_names, count_helper_parts};
use crate::classic_theme::render::{CommonStylesheet, render_structure, render_stylesheet};
use crate::classic_theme::report::HelperPartCounts;
use crate::classic_theme::rules::{THIN_BOARD_LOOKS, shared_rule};

const SCREEN_WIDTH: &str = "SCREEN_WIDTH";
const SCREEN_HEIGHT: &str = "SCREEN_HEIGHT";

fn known_sizes() -> Vec<(String, PictureSize)> {
    [
        ("tab_01.sub", [30.0, 20.0]),
        ("tab_02.sub", [30.0, 20.0]),
        ("tab_03.sub", [30.0, 20.0]),
        ("base.tga", [100.0, 50.0]),
        ("wide.tga", [256.0, 37.0]),
        ("slot.sub", [32.0, 32.0]),
        ("icon.tga", [16.0, 16.0]),
        ("d:/ymir work/ui/public/scrollbar_thin_up_button_01.sub", [9.0, 9.0]),
        ("d:/ymir work/ui/game/windows/sliderbar.sub", [90.0, 9.0]),
    ]
    .map(|(path, size)| (path.to_string(), size))
    .to_vec()
}

fn catalogue(extra: Vec<(String, PictureSize)>) -> PictureCatalogue {
    PictureCatalogue::with_known_sizes(known_sizes().into_iter().chain(extra))
}

fn thin_board_edge_sizes(source_type: &str, thickness: f64) -> Vec<(String, PictureSize)> {
    let look = THIN_BOARD_LOOKS.iter().find(|(name, _)| *name == source_type).map(|(_, look)| look).unwrap();
    look.edge_pictures.iter().map(|path| (path.clone(), [thickness, thickness])).collect()
}

fn symbol(name: &str) -> Value {
    json!({ "symbol": name })
}

fn linear(symbol: &str, factor: f64, constant: f64) -> Value {
    json!({"expression": "test", "linear": {"terms": {symbol: factor}, "constant": constant}})
}

fn floor_division(dividend: Value, divisor: Value) -> Value {
    json!({"expression": "test", "operator": "//", "operands": [dividend, divisor]})
}

fn window_with(children: Vec<Value>, overrides: Value) -> Value {
    let mut window = json!({"name": "TestWindow", "x": 0, "y": 0, "width": 200, "height": 100, "children": children});
    for (key, value) in overrides.as_object().unwrap() {
        window[key] = value.clone();
    }
    window
}

fn tab_button(name: &str, kind: &str, prefix: &str) -> Value {
    json!({"name": name, "type": kind, "x": 0, "y": 0, "default_image": format!("{prefix}_01.sub"), "over_image": format!("{prefix}_02.sub"),
           "down_image": format!("{prefix}_03.sub")})
}

fn translate<'a>(pictures: &'a PictureCatalogue, window: &Value, screen_name: &str) -> (Part, ScreenTranslator<'a>) {
    let mut translator = ScreenTranslator::new(screen_name, pictures);
    let root = translator.translate(window);
    (root, translator)
}

fn find<'a>(part: &'a Part, identifier: &str) -> Option<&'a Part> {
    if part.identifier.as_deref() == Some(identifier) {
        return Some(part);
    }
    part.children.iter().find_map(|child| find(child, identifier))
}

fn found<'a>(part: &'a Part, identifier: &str) -> &'a Part {
    find(part, identifier).unwrap_or_else(|| panic!("no part {identifier}"))
}

fn declarations(part: &Part) -> Vec<(&str, &str)> {
    part.declarations.iter().collect()
}

fn declaration<'a>(part: &'a Part, property: &str) -> &'a str {
    part.declarations.get(property).unwrap_or_else(|| panic!("no {property} on {:?}", part.identifier))
}

// -- placement ------------------------------------------------------------------------------------------------------

#[test]
fn root_at_the_far_edges_of_the_screen() {
    let pictures = catalogue(vec![]);
    let window = window_with(vec![], json!({"x": linear(SCREEN_WIDTH, 1.0, -176.0), "y": linear(SCREEN_HEIGHT, 1.0, -602.0), "width": 176, "height": 565}));
    let (root, _) = translate(&pictures, &window, "test");
    assert_eq!(declarations(&root), vec![("right", "0"), ("width", "176"), ("bottom", "37"), ("height", "565")]);
}

#[test]
fn centered_root_uses_a_share_and_a_margin() {
    let pictures = catalogue(vec![]);
    let window = window_with(vec![], json!({"x": floor_division(linear(SCREEN_WIDTH, 1.0, -200.0), json!(2)), "y": 10}));
    let (root, translator) = translate(&pictures, &window, "test");
    assert_eq!(declaration(&root, "left"), "50%");
    assert_eq!(declaration(&root, "margin"), "0 0 0 -100");
    assert_eq!(declaration(&root, "top"), "10");
    assert_eq!(translator.findings.inexact_positions.total(), 1);
}

#[test]
fn full_screen_root() {
    let pictures = catalogue(vec![]);
    let (root, _) = translate(&pictures, &window_with(vec![], json!({"width": symbol(SCREEN_WIDTH), "height": symbol(SCREEN_HEIGHT)})), "test");
    assert_eq!((declaration(&root, "width"), declaration(&root, "height")), ("100%", "100%"));
}

#[test]
fn alignment_in_a_parent_of_known_size() {
    let pictures = catalogue(vec![]);
    let children = vec![
        json!({"name": "Right", "type": "window", "x": 30, "y": 5, "width": 20, "height": 10, "horizontal_align": "right"}),
        json!({"name": "Bottom", "type": "window", "x": 4, "y": 25, "width": 20, "height": 10, "vertical_align": "bottom"}),
        json!({"name": "Center", "type": "window", "x": 3, "y": 2, "width": 21, "height": 11, "horizontal_align": "center", "vertical_align": "center"}),
    ];
    let (root, _) = translate(&pictures, &window_with(children, json!({"width": 201, "height": 100})), "test");
    assert_eq!(declaration(found(&root, "right"), "left"), "171");
    assert_eq!(declaration(found(&root, "bottom"), "top"), "75");
    // Across: parent / 2 - own / 2 + x, each division rounding down; down: (parent - own) / 2 + y.
    assert_eq!(declaration(found(&root, "center"), "left"), "93");
    assert_eq!(declaration(found(&root, "center"), "top"), "46");
}

#[test]
fn alignment_in_a_parent_as_wide_as_the_screen() {
    let pictures = catalogue(vec![]);
    let children = vec![
        json!({"name": "Right", "type": "window", "x": 30, "y": 0, "width": 20, "height": 10, "horizontal_align": "right"}),
        json!({"name": "Center", "type": "image", "x": 0, "y": 0, "image": "base.tga", "horizontal_align": "center"}),
    ];
    let (root, _) = translate(&pictures, &window_with(children, json!({"width": symbol(SCREEN_WIDTH)})), "test");
    assert_eq!(declaration(found(&root, "right"), "right"), "10");
    let center = found(&root, "center");
    assert_eq!((declaration(center, "left"), declaration(center, "margin")), ("50%", "0 0 0 -50"));
}

#[test]
fn position_that_depends_on_the_screen_inside_a_fixed_parent_falls_back() {
    let pictures = catalogue(vec![]);
    let children = vec![json!({"name": "Odd", "type": "window", "x": linear(SCREEN_WIDTH, 0.5, 0.0), "y": 0, "width": 1, "height": 1})];
    let (root, translator) = translate(&pictures, &window_with(children, json!({})), "test");
    assert_eq!(declaration(found(&root, "odd"), "left"), "512");
    assert_eq!(translator.findings.reference_fallbacks.total(), 1);
}

// -- parts ----------------------------------------------------------------------------------------------------------

fn board_with_title(board_flags: Value) -> Value {
    json!({"name": "board", "type": "board", "style": board_flags, "x": 0, "y": 0, "width": 200, "height": 100, "children": [
        {"name": "TitleBar", "type": "titlebar", "style": ["attach"], "x": 8, "y": 7, "width": 185, "color": "gray", "children": [
            {"name": "TitleName", "type": "text", "x": 90, "y": 3, "text": {"locale": "TITLE", "module": "uiScriptLocale"}, "text_horizontal_align": "center"}]}]})
}

#[test]
fn board_title_bar_and_dragging() {
    let pictures = catalogue(vec![]);
    let window = window_with(vec![board_with_title(json!(["attach"]))], json!({"style": ["movable", "float"]}));
    let (root, mut translator) = translate(&pictures, &window, "test");
    assert_eq!(found(&root, "board").classes, ["board"]);
    let title_bar = found(&root, "title-bar");
    assert_eq!(title_bar.classes, ["title-bar"]);
    assert!(!title_bar.declarations.contains("height"));
    let close = found(&root, "close");
    assert_eq!((close.kind.as_str(), close.classes.clone(), close.children[0].text.as_deref()), ("button", vec!["close-button".to_string()], Some("@UI_CLOSE")));
    let title = found(&root, "title-name");
    assert_eq!(title.text.as_deref(), Some("@TITLE"));
    assert_eq!(declarations(title), vec![("width", "0"), ("text-align", "center"), ("left", "90"), ("top", "3")]);
    let style = translator.take_style();
    assert_eq!(style.draggable_identifiers, ["test-window", "board", "title-bar"]);
    assert_eq!(style.used_shared_rules[..3], ["board", "title-bar", "close-button"]);
}

#[test]
fn attach_without_a_movable_root_does_not_drag() {
    let pictures = catalogue(vec![]);
    let board = json!({"name": "board", "type": "board", "style": ["attach"], "x": 0, "y": 0, "width": 200, "height": 100});
    let (_, translator) = translate(&pictures, &window_with(vec![board], json!({})), "test");
    assert!(translator.draggable_identifiers.is_empty());
}

#[test]
fn board_with_title_bar_builds_its_own_title_bar() {
    let pictures = catalogue(vec![]);
    let board = json!({"name": "Board", "type": "board_with_titlebar", "x": 0, "y": 0, "width": 200, "height": 100, "title": "Hello"});
    let (root, _) = translate(&pictures, &window_with(vec![board], json!({})), "test");
    let title_bar = found(&root, "board-title-bar");
    assert_eq!((declaration(title_bar, "left"), declaration(title_bar, "top"), declaration(title_bar, "width")), ("8", "7", "185"));
    assert_eq!(found(&root, "board-title").text.as_deref(), Some("Hello"));
    assert_eq!(declaration(found(&root, "board-title"), "left"), "92");
    assert!(find(&root, "close").is_some());
}

#[test]
fn second_close_button_is_named_after_its_title_bar() {
    let pictures = catalogue(vec![]);
    let bars = ["First", "Second"].map(|name| json!({"name": name, "type": "titlebar", "x": 0, "y": 0, "width": 100})).to_vec();
    let (root, _) = translate(&pictures, &window_with(bars, json!({})), "test");
    assert!(find(&root, "close").is_some());
    assert!(find(&root, "second-close").is_some());
}

#[test]
fn buttons_share_a_class_when_their_look_repeats() {
    let pictures = catalogue(vec![]);
    let single = json!({"name": "Single", "type": "button", "x": 1, "y": 2, "default_image": "icon.tga", "over_image": "icon.tga", "down_image": "tab_03.sub",
                        "text": "OK", "tooltip_text": {"locale": "HINT", "module": "uiScriptLocale"}});
    let window = window_with(vec![tab_button("Tab_01", "radio_button", "tab"), tab_button("Tab_02", "radio_button", "tab"), single], json!({}));
    let (root, translator) = translate(&pictures, &window, "test");
    // A radio button's look also has `:selected`, and its class name says so.
    assert_eq!(found(&root, "tab-01").classes, ["tab-selectable"]);
    assert_eq!(translator.button_look_rules[0].0, "tab-selectable");
    let selectors: Vec<String> = translator.button_look_rules[0].1.rules("").into_iter().map(|(selector, _)| selector).collect();
    assert_eq!(selectors, ["", ":hover", ":pressed, :selected"]);
    let single_part = found(&root, "single");
    assert_eq!(declaration(single_part, "image"), "\"icon.tga\"");
    assert_eq!(single_part.state_declarations.len(), 1);
    assert_eq!(single_part.state_declarations[0].0, "pressed");
    assert_eq!(single_part.state_declarations[0].1.get("image"), Some("\"tab_03.sub\""));
    let children: Vec<(&str, Vec<String>, Option<&str>)> =
        single_part.children.iter().map(|child| (child.kind.as_str(), child.classes.clone(), child.text.as_deref())).collect();
    assert_eq!(children, vec![("text", vec!["button-label".to_string()], Some("OK")), ("tooltip", vec![], Some("@HINT"))]);
}

#[test]
fn a_button_look_does_not_take_a_class_name_of_the_shared_rules() {
    let pictures = catalogue(vec![]);
    let board_button =
        |name: &str| json!({"name": name, "type": "button", "x": 0, "y": 0, "default_image": "board_01.sub", "over_image": "tab_02.sub", "down_image": "tab_03.sub"});
    let (root, _) = translate(&pictures, &window_with(vec![board_button("A"), board_button("B")], json!({})), "test");
    assert_eq!(found(&root, "a").classes, ["board-2"]);
}

#[test]
fn list_button_text_and_colored_text_get_an_id() {
    let pictures = catalogue(vec![]);
    let button = json!({"name": "Row", "type": "button", "x": 0, "y": 0, "default_image": "tab_01.sub", "text": "Row", "text_x": 8, "text_color": 0xFFF8BF24_u32});
    let (root, _) = translate(&pictures, &window_with(vec![button], json!({})), "test");
    let label = found(&root, "row-label");
    assert_eq!(label.classes, ["button-label-left"]);
    assert_eq!(declarations(label), vec![("left", "8"), ("text-color", "#f8bf24")]);
}

#[test]
fn slot_window_becomes_one_part_per_slot() {
    let pictures = catalogue(vec![]);
    let slot_window = json!({"name": "EquipmentSlot", "type": "slot", "x": 3, "y": 3, "width": 150, "height": 182, "slot": [
        {"index": 0, "x": 39, "y": 37, "width": 32, "height": 64},
        {"index": 1, "x": 39, "y": 2, "width": 32, "height": 32},
        {"index": 2, "x": 75, "y": 2, "width": 32, "height": 32},
        {"index": {"symbol": "item.EQUIPMENT_BELT"}, "x": 39, "y": 106, "width": 32, "height": 32},
        {"index": {"expression": "item.COSTUME_SLOT_START + 1", "linear": {"terms": {"item.COSTUME_SLOT_START": 1}, "constant": 1}}, "x": 0, "y": 0, "width": 32, "height": 32}]});
    let (root, translator) = translate(&pictures, &window_with(vec![slot_window], json!({})), "test");
    let identifiers: Vec<&str> = root.children.iter().filter_map(|child| child.identifier.as_deref()).collect();
    assert_eq!(identifiers, ["equipment-slot-0", "equipment-slot-1", "equipment-slot-2", "equipment-belt", "costume-slot-start-plus-1"]);
    assert!(root.children.iter().all(|child| child.kind == "slot"));
    assert_eq!(declarations(found(&root, "equipment-slot-0")), vec![("left", "42"), ("top", "40"), ("width", "32"), ("height", "64")]);
    assert_eq!(declarations(found(&root, "equipment-belt")), vec![("left", "42"), ("top", "109")]);
    assert_eq!(translator.common_slot_size, Some([32.0, 32.0]));
}

#[test]
fn grid_table() {
    let pictures = catalogue(vec![]);
    let grid = json!({"name": "ItemSlot", "type": "grid_table", "x": 8, "y": 246, "start_index": 0, "x_count": 5, "y_count": 9, "x_step": 32, "y_step": 32, "image": "slot.sub"});
    let (root, translator) = translate(&pictures, &window_with(vec![grid], json!({})), "test");
    let part = found(&root, "item-slot");
    assert_eq!(part.kind, "slots");
    assert_eq!(
        declarations(part),
        vec![("left", "8"), ("top", "246"), ("columns", "5"), ("rows", "9"), ("cell-size", "32"), ("image", "\"slot.sub\""), ("image-fit", "tile")]
    );
    assert_eq!(translator.findings.unsupported_features.total(), 0);
}

#[test]
fn grid_table_with_blank_reports_the_base_picture() {
    let pictures = catalogue(vec![]);
    let grid = json!({"name": "Grid", "type": "grid_table", "x": 0, "y": 0, "start_index": 0, "x_count": 2, "y_count": 2, "x_step": 32, "y_step": 32,
                      "x_blank": 4, "y_blank": 6, "image": "slot.sub"});
    let (root, translator) = translate(&pictures, &window_with(vec![grid], json!({})), "test");
    assert_eq!(declaration(found(&root, "grid"), "gap"), "6 4");
    assert_eq!(translator.findings.unsupported_features.total(), 1);
}

#[test]
fn text_alignment() {
    let pictures = catalogue(vec![]);
    let texts = vec![
        json!({"name": "Plain", "type": "text", "x": 5, "y": 6, "text": "a"}),
        json!({"name": "Right", "type": "text", "x": 3, "y": 3, "text": "b", "horizontal_align": "right", "text_horizontal_align": "right"}),
        json!({"name": "Middle", "type": "text", "x": 0, "y": 0, "text": "c", "all_align": "center"}),
        json!({"name": "Down", "type": "text", "x": 1, "y": 2, "text": "d", "text_vertical_align": "center"}),
        json!({"name": "Korean", "type": "text", "x": 0, "y": 0, "text": "\u{ce90}\u{b9ad}\u{d130}", "r": 1.0, "g": 0.5, "b": 0.0, "fontsize": "LARGE", "outline": 1}),
    ];
    let (root, translator) = translate(&pictures, &window_with(texts, json!({})), "test");
    assert_eq!(declarations(found(&root, "plain")), vec![("left", "5"), ("top", "6")]);
    assert_eq!(declarations(found(&root, "right")), vec![("width", "0"), ("text-align", "end"), ("left", "197"), ("top", "3")]);
    assert_eq!(
        declarations(found(&root, "middle")),
        vec![("width", "100%"), ("height", "100%"), ("text-align", "center center"), ("left", "0"), ("top", "0")]
    );
    assert_eq!(declarations(found(&root, "down")), vec![("height", "0"), ("text-align", "start center"), ("left", "1"), ("top", "2")]);
    let korean = found(&root, "korean");
    assert_eq!((korean.text.as_deref(), declaration(korean, "text-color"), declaration(korean, "font-size")), (Some(""), "#ff8000", "14"));
    assert_eq!(translator.findings.blanked_texts.total(), 1);
    assert_eq!(translator.findings.unsupported_features.count_of("yazı dış çizgisi (`outline`)"), 1);
}

#[test]
fn text_with_children_is_wrapped() {
    let pictures = catalogue(vec![]);
    let text = json!({"name": "Label", "type": "text", "x": 17, "y": 63, "text": "Name", "children": [
        {"name": "Slot", "type": "image", "x": 43, "y": -2, "image": "base.tga"}]});
    let (root, _) = translate(&pictures, &window_with(vec![text], json!({})), "test");
    let anchor = found(&root, "label-anchor");
    assert_eq!(declarations(anchor), vec![("left", "17"), ("width", "0"), ("top", "63"), ("height", "0")]);
    let identifiers: Vec<&str> = anchor.children.iter().filter_map(|child| child.identifier.as_deref()).collect();
    assert_eq!(identifiers, ["label", "slot"]);
}

#[test]
fn expanded_image_rectangle_and_scale() {
    let pictures = catalogue(vec![]);
    let children = vec![
        json!({"name": "Stretched", "type": "expanded_image", "x": 0, "y": 0, "image": "base.tga", "x_scale": 2.0, "y_scale": 0.5}),
        json!({"name": "Repeated", "type": "expanded_image", "x": 0, "y": 0, "image": "base.tga", "rect": [0.0, 0.0, 1.5, 0.0]}),
        json!({"name": "Cropped", "type": "expanded_image", "x": 0, "y": 0, "image": "base.tga", "rect": [0.0, 0.0, -0.5, 0.0]}),
        json!({"name": "Shifted", "type": "expanded_image", "x": 0, "y": 0, "image": "base.tga", "rect": [-0.5, 0.0, 0.0, 0.0]}),
        json!({"name": "Bar", "type": "expanded_image", "x": 263, "y": 0, "image": "wide.tga", "rect": [0.0, 0.0, linear(SCREEN_WIDTH, 1.0 / 256.0, -519.0 / 256.0), 0.0]}),
    ];
    let (root, translator) = translate(&pictures, &window_with(children, json!({"width": symbol(SCREEN_WIDTH)})), "test");
    let stretched = found(&root, "stretched");
    assert_eq!((declaration(stretched, "width"), declaration(stretched, "height")), ("200", "25"));
    assert!(!stretched.declarations.contains("image-fit"));
    let repeated = found(&root, "repeated");
    assert_eq!((declaration(repeated, "width"), declaration(repeated, "height"), declaration(repeated, "image-fit")), ("250", "50", "tile"));
    assert_eq!(declaration(found(&root, "cropped"), "width"), "50");
    assert_eq!(translator.findings.unsupported_features.total(), 1);
    let bar = found(&root, "bar");
    assert_eq!((declaration(bar, "left"), declaration(bar, "right"), declaration(bar, "width")), ("263", "0", "auto"));
}

#[test]
fn ready_made_parts() {
    let pictures = catalogue(vec![]);
    let children = vec![
        json!({"name": "Thin", "type": "thinboard", "x": 0, "y": 0, "width": 10, "height": 100}),
        json!({"name": "Bar", "type": "slotbar", "x": 0, "y": 0, "width": 50, "height": 18}),
        json!({"name": "Fill", "type": "bar", "x": 0, "y": 0, "width": 50, "height": 18, "color": 0x80000000_u32}),
        json!({"name": "Rule", "type": "line", "x": 0, "y": 0, "width": 50, "height": 0, "color": 0xFFFFFFFF_u32}),
        json!({"name": "Health", "type": "gauge", "x": 0, "y": 0, "width": 95, "color": "red"}),
        json!({"name": "Scroll", "type": "scrollbar", "x": 0, "y": 0, "size": 120}),
        json!({"name": "Name", "type": "editline", "x": 0, "y": 0, "width": 90, "height": 18, "input_limit": 12, "secret_flag": 1}),
        json!({"name": "Skipped", "type": "horizontal_separator", "x": 0, "y": 0, "width": 10}),
    ];
    let (root, translator) = translate(&pictures, &window_with(children, json!({})), "test");
    let thin = found(&root, "thin");
    // The edge pictures are unknown here, so the fill cannot be shown to match the frame: a helper part.
    assert_eq!((thin.classes.clone(), declaration(thin, "width"), thin.children[0].classes.clone()), (vec!["thin-board".to_string()], "32", vec!["thin-board-fill".to_string()]));
    assert!(translator.used_shared_rules.contains(&"thin-board-fill-part"));
    assert!(translator.used_shared_rules.contains(&"edge-lines"));
    let edge_classes: Vec<&str> = found(&root, "bar").children.iter().map(|child| child.classes[0].as_str()).collect();
    assert_eq!(edge_classes, ["edge-top", "edge-right", "edge-bottom", "edge-left"]);
    assert_eq!(declaration(found(&root, "fill"), "background"), "#00000080");
    assert_eq!((declaration(found(&root, "rule"), "width"), declaration(found(&root, "rule"), "height")), ("50", "1"));
    assert_eq!(declaration(found(&root, "health-fill"), "image"), "\"d:/ymir work/ui/pattern/gauge_red.tga\"");
    let scroll_children: Vec<&str> = found(&root, "scroll").children[1..].iter().filter_map(|child| child.identifier.as_deref()).collect();
    assert_eq!(scroll_children, ["scroll-handle", "scroll-up", "scroll-down"]);
    let name = found(&root, "name");
    assert_eq!((name.kind.as_str(), name.comment.as_deref()), ("input", Some("input_limit 12, secret_flag")));
    assert!(find(&root, "skipped").is_none());
    assert_eq!(translator.findings.skipped_types.rows().iter().map(|row| (row.0.as_str(), row.2)).collect::<Vec<_>>(), vec![("horizontal_separator", 1)]);
    assert_eq!(translator.findings.unsupported_types.keys().collect::<Vec<_>>(), ["gauge", "scrollbar"]);
    assert!(translator.used_shared_rules.contains(&"slot-bar"));
}

#[test]
fn thin_board_fill_is_the_frame_fill_only_when_it_covers_what_the_frame_leaves() {
    let thin = json!({"name": "Thin", "type": "thinboard", "x": 0, "y": 0, "width": 100, "height": 100});
    let pictures = catalogue(thin_board_edge_sizes("thinboard", 16.0));
    let (root, translator) = translate(&pictures, &window_with(vec![thin.clone()], json!({})), "test");
    assert!(found(&root, "thin").children.is_empty());
    assert!(translator.used_shared_rules.contains(&"thin-board-fill-color"));
    assert!(!translator.used_shared_rules.contains(&"thin-board-fill-part"));
    // Edges thinner than the inset of the fill: the areas differ, the helper part stays.
    let pictures = catalogue(thin_board_edge_sizes("thinboard", 12.0));
    let (root, translator) = translate(&pictures, &window_with(vec![thin.clone()], json!({})), "test");
    assert_eq!(found(&root, "thin").children[0].classes, ["thin-board-fill"]);
    assert!(translator.used_shared_rules.contains(&"thin-board-fill-part"));
    // A picture at 0.8 opacity has no `frame-fill` form whatever the sizes are.
    let mut gold = thin;
    gold["type"] = json!("thinboard_gold");
    let pictures = catalogue(thin_board_edge_sizes("thinboard_gold", 16.0));
    let (root, _) = translate(&pictures, &window_with(vec![gold], json!({})), "test");
    assert_eq!(found(&root, "thin").children[0].classes, ["thin-board-gold-fill"]);
}

#[test]
fn box_outline_and_boxed_board_border() {
    let pictures = catalogue(vec![]);
    let children = vec![
        json!({"name": "Frame", "type": "box", "x": 0, "y": 0, "width": 50, "height": 40, "color": 0xFF112233_u32}),
        json!({"name": "Boxed", "type": "boxed_board", "x": 0, "y": 0, "width": 50, "height": 40, "base_color": 0xFF000000_u32}),
    ];
    let (root, translator) = translate(&pictures, &window_with(children, json!({})), "test");
    let frame = found(&root, "frame");
    // The lines of a box lie on the inner border of a rectangle one pixel larger: one helper carries them.
    assert_eq!(frame.children[0].classes, ["box-outline"]);
    assert_eq!(frame.descendant_rules, vec![(" .box-outline".to_string(), Declarations::from([("border-color", "#112233")]))]);
    assert!(shared_rule("box-outline").lines[0].contains("left: 0; top: 0; right: -1; bottom: -1;"));
    let boxed = found(&root, "boxed");
    assert!(boxed.children.is_empty());
    assert_eq!((declaration(boxed, "background"), declaration(boxed, "border-color")), ("#000000", "#4d4d4d"));
    assert!(translator.findings.unsupported_types.is_empty());
    let mut counts = HelperPartCounts::default();
    count_helper_parts(&root, &mut counts);
    assert_eq!(counts, HelperPartCounts { box_outlines: 1, ..HelperPartCounts::default() });
}

#[test]
fn unread_keys_and_missing_pictures_are_reported() {
    let pictures = catalogue(vec![]);
    let children = vec![
        json!({"name": "Picture", "type": "image", "x": 0, "y": 0, "image": "base.tga", "alpha": 0.5}),
        json!({"name": "Nowhere", "type": "image", "x": 0, "y": 0, "image": "nowhere.tga"}),
    ];
    let (root, translator) = translate(&pictures, &window_with(children, json!({})), "test");
    assert!(find(&root, "picture").is_some());
    assert_eq!(translator.findings.ignored_keys.keys().collect::<Vec<_>>(), ["image / alpha"]);
    assert_eq!(translator.findings.missing_pictures.keys().collect::<Vec<_>>(), ["nowhere.tga"]);
}

// -- theme files ----------------------------------------------------------------------------------------------------

fn rendered_board_screen() -> (String, String) {
    let pictures = catalogue(vec![]);
    let board = json!({"name": "board", "type": "board", "style": ["attach"], "x": 0, "y": 0, "width": 200, "height": 100, "children": [
        {"name": "Ok", "type": "button", "x": 5, "y": 6, "default_image": "tab_01.sub", "over_image": "tab_02.sub", "down_image": "tab_03.sub", "text": "Say \"ok\""}]});
    let (root, mut translator) = translate(&pictures, &window_with(vec![board], json!({"style": ["movable"]})), "test");
    let style = translator.take_style();
    (render_structure(&root, "test", "uiscript/test.py"), render_stylesheet(&root, &style, "test", "uiscript/test.py", &CommonStylesheet::default()))
}

#[test]
fn structure_file() {
    let (structure, _) = rendered_board_screen();
    assert!(structure.contains("window#test-window {\n    panel#board.board {\n"), "{structure}");
    assert!(structure.contains("        button#ok { text.button-label \"Say \\\"ok\\\"\" }\n"), "{structure}");
}

#[test]
fn style_file_puts_place_first_and_leaves_the_shared_rules_to_the_common_file() {
    let (_, style) = rendered_board_screen();
    assert!(style.contains("#ok { left: 5; top: 6; image: \"tab_01.sub\"; }"), "{style}");
    assert!(style.contains("#ok:hover { image: \"tab_02.sub\"; }"));
    assert!(style.contains("#test-window, #board { drag: window; }"));
    assert!(style.contains("common.css"));
    assert!(!style.contains("position: absolute"));
    assert!(!style.contains(".board {"));
}

#[test]
fn every_property_written_is_known_to_the_client() {
    let style_source = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../src/client/ui/src/style.rs");
    let Ok(source) = std::fs::read_to_string(style_source) else {
        return;
    };
    let Some(start) = source.find("KNOWN_PROPERTIES: &[&str] = &[") else {
        return;
    };
    let listing = &source[start..];
    let listing = &listing[..listing.find("];").unwrap()];
    let quoted = regex::Regex::new(r#""([a-z\-]+)""#).unwrap();
    let known: std::collections::BTreeSet<&str> = quoted.captures_iter(listing).map(|captures| captures.get(1).unwrap().as_str()).collect();
    let (_, mut style) = rendered_board_screen();
    for rule in crate::classic_theme::rules::SHARED_RULES.iter() {
        style.push_str(&rule.lines.join("\n"));
    }
    let property = regex::Regex::new(r"[{;]\s*([a-z\-]+):").unwrap();
    let unknown: Vec<&str> = property.captures_iter(&style).map(|captures| captures.get(1).unwrap().as_str()).filter(|name| !known.contains(name)).collect();
    assert!(unknown.is_empty(), "{unknown:?}");
}

fn screens(windows: Vec<(&str, Vec<Value>)>, pictures: &PictureCatalogue) -> Vec<(String, Part, ScreenStyle)> {
    windows
        .into_iter()
        .map(|(name, children)| {
            let (root, mut translator) = translate(pictures, &window_with(children, json!({})), name);
            (name.to_string(), root, translator.take_style())
        })
        .collect()
}

fn common_of(screens: &[(String, Part, ScreenStyle)]) -> CommonStylesheet {
    CommonStylesheet::from_screens(screens.iter().map(|(name, _, style)| (name.as_str(), style)))
}

#[test]
fn shared_rules_come_from_every_screen_and_are_written_once() {
    let pictures = catalogue(vec![]);
    let board = json!({"name": "board", "type": "board", "x": 0, "y": 0, "width": 200, "height": 100});
    let bar = json!({"name": "Bar", "type": "slotbar", "x": 0, "y": 0, "width": 50, "height": 18});
    let scroll = json!({"name": "Scroll", "type": "scrollbar", "x": 0, "y": 0, "size": 120});
    let common = common_of(&screens(vec![("first", vec![board]), ("second", vec![bar, scroll])], &pictures));
    assert_eq!(common.shared_rule_keys, ["board", "edge-lines", "slot-bar", "scroll-bar"]);
    let style = common.render();
    assert!(style.find("* { position: absolute; }").unwrap() < style.find(".board {").unwrap());
    assert_eq!(style.matches(".edge-top    {").count(), 1);
    assert!(!style.contains(".title-bar"));
}

#[test]
fn a_look_under_one_class_name_in_several_screens_moves_to_the_common_file() {
    let pictures = catalogue(vec![]);
    let tab = |name: &str, prefix: &str| tab_button(name, "radio_button", prefix);
    let screens = screens(
        vec![("first", vec![tab("A", "tab"), tab("B", "tab")]), ("second", vec![tab("C", "tab"), tab("D", "tab")]), ("third", vec![tab("E", "other"), tab("F", "other")])],
        &pictures,
    );
    let common = common_of(&screens);
    assert_eq!(common.shared_looks.keys().collect::<Vec<_>>(), ["tab-selectable"]);
    assert!(common.conflicting_looks.is_empty());
    assert!(common.render().contains(".tab-selectable:pressed, .tab-selectable:selected { image: \"tab_03.sub\"; }"));
    let first_style = render_stylesheet(&screens[0].1, &screens[0].2, "first", "uiscript/first.py", &common);
    assert!(!first_style.contains(".tab-selectable"));
    // A look only one screen has stays in that screen's file.
    let third_style = render_stylesheet(&screens[2].1, &screens[2].2, "third", "uiscript/third.py", &common);
    assert!(third_style.contains(".other-selectable { image: \"other_01.sub\"; }"));
    assert!(!common.render().contains("other"));
}

#[test]
fn one_class_name_with_different_looks_is_a_conflict_and_stays_in_the_screens() {
    let pictures = catalogue(vec![]);
    let with_disabled = |name: &str| {
        let mut button = tab_button(name, "button", "tab");
        button["disable_image"] = json!("tab_03.sub");
        button
    };
    let screens = screens(
        vec![("first", vec![tab_button("A", "button", "tab"), tab_button("B", "button", "tab")]), ("second", vec![with_disabled("C"), with_disabled("D")])],
        &pictures,
    );
    let common = common_of(&screens);
    assert!(common.shared_looks.is_empty());
    assert_eq!(common.conflicting_looks.get("tab"), Some(&vec!["first".to_string(), "second".to_string()]));
    for (name, root, style) in &screens {
        assert!(render_stylesheet(root, style, name, "uiscript/x.py", &common).contains(".tab { image: \"tab_01.sub\"; }"));
    }
    assert!(!common.render().contains(".tab"));
}

#[test]
fn picture_spelling_does_not_make_two_looks() {
    let pictures = catalogue(vec![]);
    let upper = |name: &str| {
        let mut button = tab_button(name, "radio_button", "tab");
        button["default_image"] = json!("TAB_01.sub");
        button
    };
    let screens = screens(
        vec![("first", vec![tab_button("A", "radio_button", "tab"), tab_button("B", "radio_button", "tab")]), ("second", vec![upper("A"), upper("B")])],
        &pictures,
    );
    assert_eq!(common_of(&screens).shared_looks.keys().collect::<Vec<_>>(), ["tab-selectable"]);
}

#[test]
fn usual_slot_size_is_common_and_a_screen_overrides_it() {
    let pictures = catalogue(vec![]);
    let slot_window = |size: u32, count: u32| {
        let slots: Vec<Value> = (0..count).map(|index| json!({"index": index, "x": 0, "y": 0, "width": size, "height": size})).collect();
        json!({"name": "Slots", "type": "slot", "x": 0, "y": 0, "width": 100, "height": 100, "slot": slots})
    };
    let screens = screens(vec![("first", vec![slot_window(32, 3)]), ("second", vec![slot_window(40, 2)])], &pictures);
    let common = common_of(&screens);
    assert_eq!(common.slot_size, Some([32.0, 32.0]));
    assert!(common.render().contains("slot { width: 32; height: 32; }"));
    assert!(!render_stylesheet(&screens[0].1, &screens[0].2, "first", "x", &common).contains("slot {"));
    assert!(render_stylesheet(&screens[1].1, &screens[1].2, "second", "x", &common).contains("slot { width: 40; height: 40; }"));
}

// -- names table ----------------------------------------------------------------------------------------------------

fn inventory_window() -> Value {
    json!({"name": "InventoryWindow", "x": 0, "y": 0, "width": 200, "height": 100, "style": ["movable"], "children": [
        {"name": "Equipment_Base", "type": "image", "x": 0, "y": 0, "image": "base.tga", "children": [
            {"name": "EquipmentSlot", "type": "slot", "x": 0, "y": 0, "width": 100, "height": 50,
             "slot": [{"index": 0, "x": 0, "y": 0, "width": 32, "height": 32}, {"index": 1, "x": 40, "y": 0, "width": 32, "height": 32}]}]},
        {"name": "ItemSlot", "type": "grid_table", "x": 0, "y": 50, "start_index": 0, "x_count": 2, "y_count": 1, "x_step": 32, "y_step": 32}]})
}

fn table(entry: Value) -> Result<NameTable, NameTableError> {
    NameTable::from_data(&json!({"screens": {"inventorywindow": entry}}))
}

/// The renamed screen, its style facts and the renamed ids.
type AppliedNames = (Part, ScreenStyle, Vec<(String, String)>);

fn apply(entry: Value) -> Result<AppliedNames, NameTableError> {
    let pictures = catalogue(vec![]);
    let (mut root, mut translator) = translate(&pictures, &inventory_window(), "inventorywindow");
    let mut style = translator.take_style();
    let renamed = apply_screen_names(&mut root, &mut style, &table(entry)?.for_screen("inventorywindow"), "inventorywindow")?;
    Ok((root, style, renamed))
}

fn error_of<T>(result: Result<T, NameTableError>) -> String {
    match result {
        Ok(_) => panic!("expected a names table error"),
        Err(error) => error.0,
    }
}

#[test]
fn ids_are_renamed_and_everything_else_stays() {
    let (root, style, renamed) = apply(json!({"identifiers": {"inventory-window": "inventory", "equipment-slot-0": "body", "item-slot": "bag"}})).unwrap();
    assert_eq!(root.identifier.as_deref(), Some("inventory"));
    assert!(find(&root, "body").is_some());
    assert!(find(&root, "equipment-slot-1").is_some());
    assert!(find(&root, "equipment-slot-0").is_none());
    assert_eq!(style.draggable_identifiers, ["inventory"]);
    let pairs = |list: &[(&str, &str)]| list.iter().map(|(old, new)| (old.to_string(), new.to_string())).collect::<Vec<_>>();
    assert_eq!(renamed, pairs(&[("inventory-window", "inventory"), ("equipment-slot-0", "body"), ("item-slot", "bag")]));
    let text = render_stylesheet(&root, &style, "inventory", "x", &CommonStylesheet::default());
    assert!(text.contains("#inventory { drag: window; }"));
    assert!(text.contains("#body { left: 0; top: 0; }"));
}

#[test]
fn two_ids_can_swap_names() {
    let (root, _, _) = apply(json!({"identifiers": {"equipment-slot-0": "equipment-slot-1", "equipment-slot-1": "equipment-slot-0"}})).unwrap();
    assert_eq!(declaration(found(&root, "equipment-slot-0"), "left"), "40");
}

#[test]
fn names_table_errors() {
    assert!(error_of(apply(json!({"identifiers": {"no-such-part": "body"}}))).contains("ekranda yok: no-such-part"));
    assert!(error_of(apply(json!({"identifiers": {"equipment-slot-0": "item-slot"}}))).contains("`item-slot` çakışıyor"));
    assert!(error_of(apply(json!({"identifiers": {"equipment-slot-0": "body", "equipment-slot-1": "body"}}))).contains("`body` çakışıyor"));
    assert!(error_of(apply(json!({"additional_parts": [{"parent": "nowhere", "kind": "tooltip"}]}))).contains("üst parçası `nowhere`"));
    assert!(error_of(apply(json!({"additional_parts": [{"parent": "equipment-base", "kind": "tooltip", "identifier": "item-slot"}]}))).contains("`item-slot` ekranda zaten var"));
    assert!(error_of(table(json!({"identifers": {}}))).contains("bilinmeyen anahtar: identifers"));
    assert!(error_of(table(json!({"identifiers": {"item-slot": "Bag Slot"}}))).contains("geçersiz ad 'Bag Slot'"));
    assert!(error_of(table(json!({"additional_parts": [{"kind": "tooltip"}]}))).contains("`parent` ve `kind`"));
    assert!(error_of(table(json!({"source": "locale/tr/ui"}))).contains("uiscript, locale/common/ui ('locale/tr/ui' yazıyor)"));
    assert!(error_of(table(json!({"centered": "yes"}))).contains("`centered` true ya da false"));
    assert!(error_of(table(json!({"additional_parts": [{"parent": "equipment-base", "kind": "panel", "under_siblings": "yes"}]}))).contains("`under_siblings` true ya da false"));
    for broken in [json!({"selector": "#body"}), json!({"selector": "", "declarations": {"left": "1"}}), json!({"selector": "#body", "declarations": {"left": 1}}), json!("#body { left: 1; }")] {
        assert!(error_of(table(json!({"state_rules": [broken]}))).contains("durum kuralı"));
    }
}

#[test]
fn additional_parts_go_into_their_renamed_parent() {
    let (root, style, _) = apply(json!({"identifiers": {"equipment-base": "equipment", "item-slot": "bag"}, "additional_parts": [
        {"parent": "equipment", "kind": "tooltip", "identifier": "equipment-tooltip"},
        {"parent": "bag", "kind": "tooltip", "identifier": "bag-tooltip"}]}))
    .unwrap();
    let last = found(&root, "equipment").children.last().unwrap();
    assert_eq!((last.kind.as_str(), last.identifier.as_deref()), ("tooltip", Some("equipment-tooltip")));
    let bag_children: Vec<(&str, Option<&str>, Option<&str>)> =
        found(&root, "bag").children.iter().map(|child| (child.kind.as_str(), child.identifier.as_deref(), child.text.as_deref())).collect();
    assert_eq!(bag_children, vec![("tooltip", Some("bag-tooltip"), None)]);
    assert!(style.used_shared_rules.contains(&"tooltip"));
    assert!(render_structure(&root, "inventory", "x").contains("slots#bag {\n        tooltip#bag-tooltip\n    }"));
}

#[test]
fn an_additional_part_can_go_under_its_siblings() {
    let (root, _, _) = apply(json!({"identifiers": {"equipment-base": "equipment"}, "additional_parts": [
        {"parent": "equipment", "kind": "panel", "identifier": "picture-under", "under_siblings": true},
        {"parent": "equipment", "kind": "panel", "identifier": "picture-over"}]}))
    .unwrap();
    let children = &found(&root, "equipment").children;
    assert_eq!(children.first().unwrap().identifier.as_deref(), Some("picture-under"));
    assert_eq!(children.last().unwrap().identifier.as_deref(), Some("picture-over"));
}

#[test]
fn a_centered_screen_opens_in_the_middle_whatever_its_script_says() {
    let (root, _, _) = apply(json!({"centered": true})).unwrap();
    assert_eq!((declaration(&root, "left"), declaration(&root, "top"), declaration(&root, "margin")), ("50%", "50%", "-50 0 0 -100"));
    assert_eq!((declaration(&root, "width"), declaration(&root, "height")), ("200", "100"));
}

#[test]
fn the_table_can_replace_the_text_of_a_tooltip() {
    let pictures = catalogue(vec![]);
    let window = json!({"name": "InventoryWindow", "x": 0, "y": 0, "width": 200, "height": 100, "children": [
        {"name": "SortButton", "type": "button", "x": 0, "y": 0, "tooltip_text": "Organize"},
        {"name": "OtherButton", "type": "button", "x": 9, "y": 0, "tooltip_text": "Other"},
        {"name": "PlainButton", "type": "button", "x": 18, "y": 0}]});
    let apply = |entry: Value| {
        let (mut root, mut translator) = translate(&pictures, &window, "inventorywindow");
        let mut style = translator.take_style();
        apply_screen_names(&mut root, &mut style, &table(entry)?.for_screen("inventorywindow"), "inventorywindow").map(|_| root)
    };
    // The table speaks of the parts by their new ids.
    let root = apply(json!({"identifiers": {"sort-button": "sort"}, "tooltip_texts": {"sort": "Düzenle"}})).unwrap();
    let text = render_structure(&root, "inventory", "x");
    assert!(text.contains("button#sort { tooltip \"Düzenle\" }"), "{text}");
    assert!(text.contains("button#other-button { tooltip \"Other\" }"), "{text}");
    assert!(error_of(apply(json!({"tooltip_texts": {"nowhere": "a"}}))).contains("`nowhere` ekranda yok"));
    assert!(error_of(apply(json!({"tooltip_texts": {"plain-button": "a"}}))).contains("`plain-button` parçasının yazılı ipucu yok"));
    assert!(error_of(table(json!({"tooltip_texts": {"sort-button": ""}}))).contains("boş olmayan bir metin"));
    assert!(error_of(table(json!({"tooltip_texts": ["sort-button"]}))).contains("`tooltip_texts` bir sözlük"));
}

#[test]
fn the_table_can_replace_the_text_of_a_part() {
    let pictures = catalogue(vec![]);
    let window = json!({"name": "ExchangeDialog", "x": 0, "y": 0, "width": 200, "height": 100, "children": [
        {"name": "GemLabel", "type": "text", "x": 0, "y": 0, "text": "Gaya"},
        {"name": "OtherLabel", "type": "text", "x": 0, "y": 20, "text": "Other"},
        {"name": "PlainButton", "type": "button", "x": 18, "y": 0}]});
    let apply = |entry: Value| {
        let (mut root, mut translator) = translate(&pictures, &window, "inventorywindow");
        let mut style = translator.take_style();
        apply_screen_names(&mut root, &mut style, &table(entry)?.for_screen("inventorywindow"), "inventorywindow").map(|_| root)
    };
    // The table speaks of the parts by their new ids.
    let root = apply(json!({"identifiers": {"gem-label": "gem"}, "texts": {"gem": "@GEM_SYSTEM_NAME"}})).unwrap();
    let text = render_structure(&root, "trade", "x");
    assert!(text.contains("text#gem \"@GEM_SYSTEM_NAME\""), "{text}");
    assert!(text.contains("text#other-label \"Other\""), "{text}");
    assert!(error_of(apply(json!({"texts": {"nowhere": "a"}}))).contains("`nowhere` ekranda yok"));
    assert!(error_of(apply(json!({"texts": {"plain-button": "a"}}))).contains("`plain-button` parçasının kendi yazısı yok"));
    assert!(error_of(table(json!({"texts": {"gem": ""}}))).contains("`texts` içinde `gem` boş olmayan bir metin"));
    assert!(error_of(table(json!({"texts": ["gem"]}))).contains("`texts` bir sözlük"));
}

#[test]
fn state_rules_follow_the_rules_of_the_parts() {
    let (root, style, _) = apply(json!({"identifiers": {"equipment-slot-0": "body"}, "state_rules": [
        {"selector": "#body.worn-out", "declarations": {"left": "12", "image": "\"a.tga\""}}]}))
    .unwrap();
    let text = render_stylesheet(&root, &style, "inventory", "x", &CommonStylesheet::default());
    assert!(text.trim_end().ends_with("#body.worn-out { left: 12; image: \"a.tga\"; }"), "{text}");
    let (root, style, _) = apply(json!({})).unwrap();
    assert!(!render_stylesheet(&root, &style, "inventory", "x", &CommonStylesheet::default()).contains("sınıflar"));
}

#[test]
fn screen_names() {
    let names = |list: &[&str]| list.iter().map(|name| name.to_string()).collect::<Vec<_>>();
    let renamed = table(json!({"screen": "inventory"})).unwrap();
    let pairs: Vec<(String, String)> = renamed.screen_names(&names(&["inventorywindow", "taskbar"])).unwrap();
    assert_eq!(pairs, vec![("inventorywindow".into(), "inventory".into()), ("taskbar".into(), "taskbar".into())]);
    assert!(error_of(renamed.screen_names(&names(&["taskbar"]))).contains("dökümde yok: inventorywindow"));
    assert!(error_of(renamed.screen_names(&names(&["inventory", "inventorywindow"]))).contains("iki ekrana düşüyor"));
    assert!(error_of(table(json!({"screen": "common"})).unwrap().screen_names(&names(&["inventorywindow"]))).contains("ekran adı olamaz"));
    assert!(error_of(NameTable::default().screen_names(&names(&["common"]))).contains("ekran adı olamaz"));
}

#[test]
fn the_table_in_the_repository_reads() {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../client-ui/classic-theme-names.json");
    if !path.is_file() {
        return;
    }
    let table = NameTable::load(&path).unwrap();
    // The client opens the extended inventory (uiinventory.py loads InventoryWindowEx.py), so that one is "inventory".
    let inventory = table.for_screen("inventorywindowex");
    assert_eq!(inventory.screen_name.as_deref(), Some("inventory"));
    assert_eq!((inventory.renamed("equipment-weapon"), inventory.renamed("item-slot")), ("weapon", "bag"));
    assert_eq!(table.for_screen("inventorywindow").screen_name, None);
}
