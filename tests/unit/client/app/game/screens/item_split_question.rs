//! Unit tests of `src/client/app/src/game/screens/item_split_question.rs`; compiled into that module as its `tests` child.

use hyunasf_assets::formats::code_page::CodePage;
use hyunasf_assets::formats::interface_texts::InterfaceTexts;

use super::*;
use crate::game::screens::inventory_screen::InventoryScreen;
use crate::interface_theme::ThemeLibrary;

const POTIONS: QuestionedItem = QuestionedItem { cell: 2, vnum: 27001, count: 20 };

/// The question and the place of a stack in the classic inventory's bag.
fn classic_question() -> (InterfaceHost, ItemSplitQuestion, CellAddress) {
    let mut texts = InterfaceTexts::default();
    texts.add_file("PICK_ITEM_TITLE\tEşya No\n".as_bytes(), CodePage::for_language_code("tr"));
    let mut host = InterfaceHost::new(ThemeLibrary::discover().unwrap().theme_directory("classic"), texts);
    let contract = InventoryScreen::contract();
    let inventory = host.open_screen(contract.screen_name, &contract.required_ids, hyunasf_ui::ScreenRole::Window).unwrap();
    let from = CellAddress { screen: inventory, slots: host.desktop.view(inventory).unwrap().structure().find("bag").unwrap(), cell: 2 };
    let question = ItemSplitQuestion::open(&mut host).unwrap();
    (host, question, from)
}

#[test]
fn the_count_chosen_is_the_part_that_is_carried() {
    let (mut host, mut question, from) = classic_question();
    for (answer, part) in [
        (CountAnswer::Count(7), Some(StackPart { from, count: Some(7) })),
        // All of the stack is the stack itself.
        (CountAnswer::Count(20), Some(StackPart { from, count: None })),
        (CountAnswer::Cancel, None),
    ] {
        question.ask(&mut host, from, POTIONS);
        assert_eq!(question.asked_item(), Some(POTIONS));
        assert!(question.dialog.is_shown(&host));
        assert_eq!(question.answer(&mut host, answer), part);
        assert_eq!(question.asked_item(), None, "the question is over whatever the answer");
        assert!(!question.dialog.is_shown(&host));
    }
    assert_eq!(question.answer(&mut host, CountAnswer::Count(3)), None, "an answer without a question chooses nothing");
}

#[test]
fn typing_a_count_and_pressing_enter_answers_the_question() {
    let (mut host, mut question, from) = classic_question();
    question.ask(&mut host, from, POTIONS);
    host.desktop.text_typed("5");
    assert!(host.desktop.enter_pressed());
    let events = host.desktop.take_events();
    let parts: Vec<StackPart> = events.iter().filter_map(|event| question.handle_event(&mut host, event)).collect();
    assert_eq!(parts, [StackPart { from, count: Some(15) }], "the 5 was typed after the 1 the input opens with");
}

#[test]
fn a_withdrawn_question_cannot_be_answered() {
    let (mut host, mut question, from) = classic_question();
    question.ask(&mut host, from, POTIONS);
    question.withdraw(&mut host);
    assert!(!question.dialog.is_shown(&host));
    assert_eq!(question.answer(&mut host, CountAnswer::Count(3)), None);
}
