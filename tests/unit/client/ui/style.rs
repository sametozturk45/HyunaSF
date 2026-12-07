//! Unit tests of `src/client/ui/src/style.rs`; compiled into that module as its `tests` child.

use super::*;

fn sample() -> (Structure, StyleSheet) {
    let structure = Structure::parse("window#inventory { button#close.small { text \"x\" } text#money.gold }").unwrap();
    let style_sheet = StyleSheet::parse(
        "* { position: absolute; }\ntext { text-color: #ffffff; font-size: 12; }\n.gold { text-color: #ffd700; }\n#money { font-size: 14; }\nbutton:hover text { text-color: #ff0000; }\nbutton { width: 20; }\nwindow button.small { width: 15; }\nbutton:hover:pressed { width: 14; }\n",
    )
    .unwrap();
    (structure, style_sheet)
}

#[test]
fn the_most_specific_rule_wins_and_later_rules_win_among_equals() {
    let (structure, style_sheet) = sample();
    let money = style_sheet.computed_style(&structure, structure.find("money").unwrap(), &[]);
    assert_eq!(money.keyword("position"), Some("absolute"));
    assert_eq!(money.color("text-color"), Some([1.0, 215.0 / 255.0, 0.0, 1.0]));
    assert_eq!(money.number("font-size"), Some(14.0));
    let close = style_sheet.computed_style(&structure, structure.find("close").unwrap(), &[]);
    assert_eq!(close.number("width"), Some(15.0));
    assert!(close.values("text-color").is_empty() && close.number("font-size").is_none(), "nothing is inherited or shared");
}

#[test]
fn states_select_rules_on_the_part_and_on_its_ancestors() {
    let (structure, style_sheet) = sample();
    let close = structure.find("close").unwrap();
    let label = structure.element(close).children[0];
    let mut states = vec![ElementState::default(); structure.elements().len()];
    assert_eq!(style_sheet.computed_style(&structure, label, &states).color("text-color"), Some([1.0; 4]));
    states[close.index()].hovered = true;
    assert_eq!(style_sheet.computed_style(&structure, label, &states).color("text-color"), Some([1.0, 0.0, 0.0, 1.0]));
    assert_eq!(style_sheet.computed_style(&structure, close, &states).number("width"), Some(15.0), "hover alone is not hover and pressed");
    states[close.index()].pressed = true;
    assert_eq!(style_sheet.computed_styles(&structure, &states)[close.index()].number("width"), Some(14.0));
}
