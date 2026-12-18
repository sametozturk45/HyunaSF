//! Unit tests of `src/client/core/src/quest_script.rs`; compiled into that module as its `tests` child.

use hyunasf_protocol::generated::headers::game_to_client as header;

use super::*;

fn packet(skin: u8, text: &[u8]) -> Vec<u8> {
    let mut bytes = Script { header: header::SCRIPT, size: (Script::WIRE_SIZE + text.len()) as u16, skin, src_size: text.len() as u16 }.to_wire_bytes();
    bytes.extend_from_slice(text);
    bytes
}

fn letters(text: &str) -> ScriptPiece {
    ScriptPiece::Letters(text.to_owned())
}

fn command(name: &str, arguments: &[(&str, &str)]) -> ScriptPiece {
    ScriptPiece::Command(ScriptCommand { name: name.to_owned(), is_end: false, arguments: arguments.iter().map(|(name, value)| ((*name).to_owned(), (*value).to_owned())).collect() })
}

#[test]
fn a_packet_is_a_skin_and_the_text_of_the_page() {
    let script = QuestScript::decode(&packet(skin::NORMAL, b"Selam[ENTER][DONE]")).unwrap();
    assert_eq!(script, QuestScript { skin: skin::NORMAL, text: b"Selam[ENTER][DONE]".to_vec() });
    // The text is not decoded here: the bytes of the server's code page come through as they are.
    assert_eq!(QuestScript::decode(&packet(skin::NO_WINDOW, b"\xFE\xF0")).unwrap().text, [0xFE, 0xF0]);
    // A text shorter than announced ends where the packet ends; a NUL byte ends it, too.
    let mut cut = packet(skin::NORMAL, b"Selam");
    cut.truncate(cut.len() - 2);
    assert_eq!(QuestScript::decode(&cut).unwrap().text, b"Sel");
    assert_eq!(QuestScript::decode(&packet(skin::NORMAL, b"Sel\0am")).unwrap().text, b"Sel");
    // A packet without its whole head is refused.
    assert!(QuestScript::decode(&[header::SCRIPT, 6]).is_err());
}

#[test]
fn a_page_is_split_into_letters_and_the_commands_of_its_tags() {
    let pieces = parse_script("Selam, Şaman![ENTER]\r\nNe istersin?[QUESTION 1;Dükkan|2;Kapat][/DELAY]").unwrap();
    let end_of_delay = ScriptPiece::Command(ScriptCommand { name: "DELAY".to_owned(), is_end: true, arguments: Vec::new() });
    // Line breaks of the text itself are dropped; letters around them are one run.
    assert_eq!(pieces, [letters("Selam, Şaman!"), command("ENTER", &[]), letters("Ne istersin?"), command("QUESTION", &[("1", "Dükkan"), ("2", "Kapat")]), end_of_delay]);
    assert_eq!(parse_script("").unwrap(), []);
    // A tag that is never closed makes the whole page unreadable.
    assert_eq!(parse_script("Selam[ENTER"), Err(ScriptSyntaxError::UnclosedTag("ENTER".to_owned())));
}

#[test]
fn arguments_are_name_and_value_pairs() {
    let only_command = |text: &str| match parse_script(text).unwrap().as_slice() {
        [ScriptPiece::Command(command)] => command.clone(),
        other => panic!("one command expected: {other:?}"),
    };
    // Blanks around the tag, before a name and at the end of names and values do not count; blanks inside do.
    let window_size = only_command("[  WINDOW_SIZE   width ;350 | height;300  ]");
    assert_eq!((window_size.name.as_str(), &window_size.arguments), ("WINDOW_SIZE", &vec![("width".to_owned(), "350".to_owned()), ("height".to_owned(), "300".to_owned())]));
    assert_eq!((window_size.integer("width"), window_size.integer("height"), window_size.integer("depth"), window_size.argument("depth")), (350, 300, 0, ""));
    let image = only_command("[INSERT_IMAGE image_type;item|idx;27001|title;Kırmızı İksir (K)|desc;|index;0|total;1]");
    assert_eq!((image.argument("title"), image.argument("desc"), image.integer("idx"), image.integer("total")), ("Kırmızı İksir (K)", "", 27_001, 1));
    // The last pair counts only with both a name and a value; a pair before a `|` may have an empty value.
    assert_eq!(only_command("[IMAGE x;10|src;]").arguments, [("x".to_owned(), "10".to_owned())]);
    assert_eq!(only_command("[IMAGE src;|x;10]").arguments, [("src".to_owned(), String::new()), ("x".to_owned(), "10".to_owned())]);
    // Numbers are read the way `atoi` reads them.
    let numbers = only_command("[COLOR r; -12abc|g;+7|b;x9]");
    assert_eq!((numbers.integer("r"), numbers.integer("g"), numbers.integer("b")), (-12, 7, 0));
}

#[test]
fn a_page_beyond_the_limits_of_the_old_client_is_refused() {
    assert_eq!(parse_script("[QUESTION |1;a]"), Err(ScriptSyntaxError::MissingArgumentName("QUESTION".to_owned())));
    let long_value = "ğ".repeat(MAXIMUM_ARGUMENT_VALUE_LENGTH + 1);
    assert_eq!(parse_script(&format!("[QUESTION 1;{long_value}]")), Err(ScriptSyntaxError::ArgumentValueTooLong("QUESTION".to_owned())));
    // As long as the limit is fine.
    assert!(parse_script(&format!("[QUESTION 1;{}]", "ğ".repeat(MAXIMUM_ARGUMENT_VALUE_LENGTH))).is_ok());
    let long_name = "n".repeat(MAXIMUM_ARGUMENT_NAME_LENGTH + 1);
    assert_eq!(parse_script(&format!("[QUESTION {long_name};a]")), Err(ScriptSyntaxError::ArgumentNameTooLong("QUESTION".to_owned())));
    assert_eq!(parse_script(&format!("[{}]", "x".repeat(MAXIMUM_TAG_LENGTH))), Err(ScriptSyntaxError::TagTooLong));
}
