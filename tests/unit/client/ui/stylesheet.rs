//! Unit tests of `src/client/ui/src/stylesheet.rs`; compiled into that module as its `tests` child.

use super::*;

#[test]
fn rules_selectors_and_values_are_read() {
    let style_sheet = StyleSheet::parse("$gold: #ffd76a;\n$inset: 4 8;\n/* the bag */\nwindow slots#bag.wide:hover, * { left: -3.5; width: 50%; height: 20px; padding: $inset; image: \"d:/ymir work/ui/a.sub\"; text-color: $gold; position: absolute }\n").unwrap();
    let rules = style_sheet.rules();
    assert_eq!(rules.len(), 2);
    let compounds = &rules[0].selector.compounds;
    assert_eq!((compounds[0].kind.as_deref(), compounds[1].kind.as_deref(), compounds[1].id.as_deref()), (Some("window"), Some("slots"), Some("bag")));
    assert_eq!((compounds[1].classes.as_slice(), compounds[1].state), (["wide".to_owned()].as_slice(), ElementState { hovered: true, ..ElementState::default() }));
    assert_eq!(rules[1].selector.compounds, [Compound::default()]);
    let values = |property: &str| rules[0].declarations.iter().find(|declaration| declaration.property == property).map(|declaration| declaration.values.clone()).unwrap();
    assert_eq!(values("left"), [Value::Number(-3.5)]);
    assert_eq!(values("width"), [Value::Percent(0.5)]);
    assert_eq!(values("height"), [Value::Number(20.0)]);
    assert_eq!(values("padding"), [Value::Number(4.0), Value::Number(8.0)]);
    assert_eq!(values("image"), [Value::Text("d:/ymir work/ui/a.sub".to_owned())]);
    assert_eq!(values("position"), [Value::Keyword("absolute".to_owned())]);
    assert_eq!(rules[0].declarations, rules[1].declarations);
}

#[test]
fn mistakes_are_reported_with_their_line() {
    let error = |source: &str| StyleSheet::parse(source).unwrap_err();
    assert_eq!(error("text {\n  colour: #fff;\n}"), ThemeError { line: 2, message: "bilinmeyen özellik: 'colour'".to_owned() });
    assert_eq!(error("text { color: $missing; }").message, "tanımlanmamış değişken: '$missing'");
    assert_eq!(error("text { width: 3em; }").message, "bilinmeyen birim: 'em'");
    assert_eq!(error("text:flying { width: 3; }").line, 1);
    assert!(StyleSheet::parse("{ width: 3; }").is_err());
    assert!(StyleSheet::parse("text { width: }").is_err());
    assert!(StyleSheet::parse("text { width: 3 height: 4; }").is_err());
    assert!(StyleSheet::parse("text { width: 3;").is_err());
    assert_eq!(StyleSheet::parse("").unwrap(), StyleSheet::default());
}

#[test]
fn a_file_built_on_a_shared_one_has_its_rules_and_variables() {
    let shared = StyleSheet::parse("$gold: #ffd700;\nbutton { width: 10; height: 20; }").unwrap();
    let screen = StyleSheet::parse_on("button { width: 30; text-color: $gold; }", &shared).unwrap();
    let structure = crate::structure::Structure::parse("button#ok").unwrap();
    let style = screen.computed_style(&structure, structure.find("ok").unwrap(), &[]);
    assert_eq!((style.number("width"), style.number("height"), style.color("text-color")), (Some(30.0), Some(20.0), Some([1.0, 215.0 / 255.0, 0.0, 1.0])));
    assert_eq!(StyleSheet::parse_on("a {\n  width: $silver; }", &shared).unwrap_err().line, 2, "lines count in the file itself");
}
