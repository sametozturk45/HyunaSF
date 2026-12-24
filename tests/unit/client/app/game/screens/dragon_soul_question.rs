//! Unit tests of `src/client/app/src/game/screens/dragon_soul_question.rs`; compiled into that module as its `tests`
//! child.

use hyunasf_assets::formats::code_page::CodePage;
use hyunasf_assets::formats::interface_texts::InterfaceTexts;

use super::*;
use crate::game::dragon_soul::{stone_inventory_place, worn_stone_place};
use crate::interface_theme::ThemeLibrary;

const VNUM: u32 = 110_000;

fn question() -> (InterfaceHost, DragonSoulQuestion) {
    let mut texts = InterfaceTexts::default();
    texts.add_file("DRAGON_SOUL_EQUIP_WARNING1\tZor.\nDRAGON_SOUL_EQUIP_WARNING2\tDevam?\n".as_bytes(), CodePage::for_language_code("tr"));
    let mut host = InterfaceHost::new(ThemeLibrary::discover().unwrap().theme_directory("modern"), texts);
    let question = DragonSoulQuestion::open(&mut host).unwrap();
    (host, question)
}

/// The user clicks the button `button_id` of the question.
fn answer(host: &mut InterfaceHost, question: &mut DragonSoulQuestion, button_id: &str) -> Option<StoneMove> {
    // The question is the only screen of the host.
    let (screen, button) = host.desktop.shown_screens().map(|(handle, view)| (handle, view.structure().find(button_id).unwrap())).next().unwrap();
    question.handle_event(host, &InterfaceEvent::ButtonClicked { screen, button })
}

#[test]
fn only_a_yes_moves_the_stone() {
    let (mut host, mut question) = question();
    let stone_move = StoneMove { vnum: VNUM, from: stone_inventory_place(4), to: worn_stone_place(0, 0) };
    for (button_id, agreed) in [("accept", Some(stone_move)), ("cancel", None)] {
        question.ask(&mut host, StoneQuestionKind::Wear, stone_move);
        assert_eq!((question.dialog.message(), question.asked_move()), ("Zor.\nDevam?", Some(stone_move)));
        assert_eq!(answer(&mut host, &mut question, button_id), agreed);
        assert_eq!(question.asked_move(), None, "the question is over whatever the answer");
        assert!(!question.dialog.is_shown(&host));
    }
    question.ask(&mut host, StoneQuestionKind::TakeOff, stone_move);
    question.withdraw(&mut host);
    assert_eq!((question.asked_move(), question.dialog.is_shown(&host)), (None, false));
}
