//! Unit tests of `src/client/app/src/game/screens/item_drop_question.rs`; compiled into that module as its `tests` child.

use hyunasf_assets::formats::code_page::CodePage;
use hyunasf_assets::formats::interface_texts::InterfaceTexts;

use super::*;
use crate::interface_theme::ThemeLibrary;

const POTIONS: QuestionedItem = QuestionedItem { cell: 2, vnum: 27001, count: 20 };
const SWORD: QuestionedItem = QuestionedItem { cell: 0, vnum: 19, count: 1 };

fn classic_question() -> (InterfaceHost, ItemDropQuestion) {
    let mut texts = InterfaceTexts::default();
    texts.add_file("HOW_MANY_ITEM_DO_YOU_DROP1\t%s atmak istiyor musun?\nHOW_MANY_ITEM_DO_YOU_DROP2\t%s %d atmak istiyor musun?\n".as_bytes(), CodePage::for_language_code("tr"));
    let mut host = InterfaceHost::new(ThemeLibrary::discover().unwrap().theme_directory("classic"), texts);
    let question = ItemDropQuestion::open(&mut host).unwrap();
    (host, question)
}

#[test]
fn the_answer_decides_what_the_server_is_asked_for() {
    let (mut host, mut question) = classic_question();
    for (answer, action) in [
        (DialogAnswer::Accept, Some(InventoryAction::DropItem { cell: 2, count: 20 })),
        (DialogAnswer::Destroy, Some(InventoryAction::DestroyItem { cell: 2 })),
        (DialogAnswer::Cancel, None),
    ] {
        question.ask(&mut host, POTIONS, None, "Kırmızı İksir");
        assert_eq!(question.questioned_item(), Some(POTIONS));
        assert_eq!(question.answer(&mut host, answer), action);
        assert_eq!(question.questioned_item(), None, "the question is over whatever the answer");
        assert!(!question.dialog.is_shown(&host));
    }
    assert_eq!(question.answer(&mut host, DialogAnswer::Accept), None, "an answer without a question asks for nothing");
}

#[test]
fn the_question_names_the_item_and_the_size_of_a_stack() {
    let (mut host, mut question) = classic_question();
    question.ask(&mut host, POTIONS, None, "Kırmızı İksir");
    assert_eq!(question.dialog.message(), "Kırmızı İksir 20 atmak istiyor musun?");
    // A new question takes the place of the open one.
    question.ask(&mut host, SWORD, None, "Kılıç");
    assert_eq!(question.dialog.message(), "Kılıç atmak istiyor musun?");
    assert_eq!(question.answer(&mut host, DialogAnswer::Accept), Some(InventoryAction::DropItem { cell: 0, count: 1 }));
    // A carried part of a stack: only that many are named and dropped, never more than there are.
    question.ask(&mut host, POTIONS, Some(7), "Kırmızı İksir");
    assert_eq!(question.dialog.message(), "Kırmızı İksir 7 atmak istiyor musun?");
    assert_eq!(question.answer(&mut host, DialogAnswer::Accept), Some(InventoryAction::DropItem { cell: 2, count: 7 }));
    question.ask(&mut host, POTIONS, Some(1), "Kırmızı İksir");
    assert_eq!(question.dialog.message(), "Kırmızı İksir atmak istiyor musun?");
    question.ask(&mut host, POTIONS, Some(99), "Kırmızı İksir");
    assert_eq!(question.answer(&mut host, DialogAnswer::Accept), Some(InventoryAction::DropItem { cell: 2, count: 20 }));
}

#[test]
fn a_withdrawn_question_cannot_be_answered() {
    let (mut host, mut question) = classic_question();
    question.ask(&mut host, POTIONS, None, "Kırmızı İksir");
    question.withdraw(&mut host);
    assert!(!question.dialog.is_shown(&host));
    assert_eq!(question.answer(&mut host, DialogAnswer::Destroy), None);
}

#[test]
fn the_escape_key_keeps_the_item() {
    let (mut host, mut question) = classic_question();
    question.ask(&mut host, POTIONS, None, "Kırmızı İksir");
    assert!(host.desktop.escape_pressed());
    let events = host.desktop.take_events();
    assert_eq!(events.iter().filter_map(|event| question.handle_event(&mut host, event)).count(), 0);
    assert_eq!(question.questioned_item(), None);
}
