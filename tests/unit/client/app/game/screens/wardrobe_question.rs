//! Unit tests of `src/client/app/src/game/screens/wardrobe_question.rs`; compiled into that module as its `tests` child.

use hyunasf_assets::formats::interface_texts::InterfaceTexts;

use super::*;
use crate::interface_theme::ThemeLibrary;

const COSTUME: QuestionedItem = QuestionedItem { cell: 7, vnum: 600_001, count: 1 };

fn asked() -> (InterfaceHost, WardrobeQuestion) {
    let mut host = InterfaceHost::new(ThemeLibrary::discover().unwrap().theme_directory("classic"), InterfaceTexts::default());
    let mut question = WardrobeQuestion::open(&mut host).unwrap();
    question.ask(&mut host, COSTUME, "Kara Zırh");
    (host, question)
}

#[test]
fn only_a_yes_breaks_the_costume_and_only_once() {
    let (mut host, mut question) = asked();
    assert_eq!(question.message(), Some(break_question("Kara Zırh").as_str()));
    assert_eq!(question.answer(&mut host, DialogAnswer::Accept), Some(COSTUME));
    assert_eq!((question.answer(&mut host, DialogAnswer::Accept), question.asked_costume(), question.message()), (None, None, None));
    let (mut host, mut question) = asked();
    assert_eq!(question.answer(&mut host, DialogAnswer::Cancel), None);
    assert_eq!(question.asked_costume(), None);
}

#[test]
fn the_escape_key_and_a_costume_that_left_its_cell_keep_the_costume() {
    let (mut host, mut question) = asked();
    assert!(host.desktop.escape_pressed());
    let events = host.desktop.take_events();
    assert_eq!(events.iter().find_map(|event| question.handle_event(&mut host, event)), None);
    assert_eq!(question.asked_costume(), None);
    let (mut host, mut question) = asked();
    question.withdraw(&mut host);
    assert_eq!(question.answer(&mut host, DialogAnswer::Accept), None);
}
