//! Unit tests of `src/client/ui/src/structure.rs`; compiled into that module as its `tests` child.

use super::*;

const SAMPLE: &str = "// the inventory\nwindow#inventory {\n    panel#board.framed.dark {\n        text#title \"@INVENTORY_TITLE\"\n        slots#bag /* filled by the game */\n        text \"a \\\"quoted\\\" word\"\n    }\n}\n";

#[test]
fn parts_nest_and_carry_their_names() {
    let structure = Structure::parse(SAMPLE).unwrap();
    assert_eq!(structure.elements().len(), 5);
    let window = structure.element(structure.roots()[0]);
    assert_eq!((window.kind.as_str(), window.id.as_deref(), window.children.len()), ("window", Some("inventory"), 1));
    let board = structure.element(structure.find("board").unwrap());
    assert_eq!(board.classes, ["framed", "dark"]);
    assert_eq!(board.parent, structure.find("inventory"));
    assert_eq!(board.children.len(), 3);
    assert_eq!(structure.element(structure.find("title").unwrap()).text.as_deref(), Some("@INVENTORY_TITLE"));
    assert_eq!(structure.element(board.children[2]).text.as_deref(), Some("a \"quoted\" word"));
    assert_eq!(structure.missing_ids(&["bag", "money", "title"]), ["money"]);
}

#[test]
fn mistakes_are_reported_with_their_line() {
    assert_eq!(Structure::parse("window#a {\n  text#a\n}").unwrap_err().line, 2);
    assert_eq!(Structure::parse("window {\n  text\n").unwrap_err(), ThemeError { line: 3, message: "'}' eksik".to_owned() });
    assert!(Structure::parse("window { 12 }").is_err());
    assert!(Structure::parse("text \"open").is_err());
    assert_eq!(Structure::parse("  \n").unwrap(), Structure::default());
}
