//! Unit tests of `src/client/app/src/game/screens/item_use_question.rs`; compiled into that module as its `tests` child.

use hyunasf_assets::formats::code_page::CodePage;
use hyunasf_assets::formats::interface_texts::InterfaceTexts;

use super::*;
use crate::interface_theme::ThemeLibrary;

const STONE_ON_SWORD: QuestionedItemPair = QuestionedItemPair { used: QuestionedItem { cell: 3, vnum: 28030, count: 1 }, target: QuestionedItem { cell: 0, vnum: 19, count: 1 } };

fn classic_question() -> (InterfaceHost, ItemUseQuestion) {
    let mut texts = InterfaceTexts::default();
    texts.add_file("ATTACH_METIN_INFO\tTaşı eklemek istiyor musun?\nREFINE_DO_YOU_SEPARATE_METIN\tTaşlar çıkarılsın mı?\n".as_bytes(), CodePage::for_language_code("tr"));
    let mut host = InterfaceHost::new(ThemeLibrary::discover().unwrap().theme_directory("classic"), texts);
    let question = ItemUseQuestion::open(&mut host).unwrap();
    (host, question)
}

#[test]
fn only_a_yes_uses_the_item_on_the_other_one() {
    let (mut host, mut question) = classic_question();
    for (answer, action) in [(DialogAnswer::Accept, Some(InventoryAction::UseItemOnItem { from: 3, to: 0 })), (DialogAnswer::Cancel, None)] {
        question.ask(&mut host, ItemUseQuestionKind::SetStone, STONE_ON_SWORD);
        assert_eq!(question.dialog.message(), "Taşı eklemek istiyor musun?");
        assert_eq!(question.questioned_items(), Some(STONE_ON_SWORD));
        assert_eq!(question.answer(&mut host, answer), action);
        assert_eq!(question.questioned_items(), None, "the question is over whatever the answer");
        assert!(!question.dialog.is_shown(&host));
    }
    question.ask(&mut host, ItemUseQuestionKind::RemoveStones, STONE_ON_SWORD);
    assert_eq!(question.dialog.message(), "Taşlar çıkarılsın mı?");
}

#[test]
fn a_withdrawn_question_and_the_escape_key_use_nothing() {
    let (mut host, mut question) = classic_question();
    question.ask(&mut host, ItemUseQuestionKind::SetStone, STONE_ON_SWORD);
    question.withdraw(&mut host);
    assert_eq!(question.answer(&mut host, DialogAnswer::Accept), None);
    question.ask(&mut host, ItemUseQuestionKind::SetStone, STONE_ON_SWORD);
    assert!(host.desktop.escape_pressed());
    let events = host.desktop.take_events();
    assert_eq!(events.iter().filter_map(|event| question.handle_event(&mut host, event)).count(), 0);
    assert_eq!(question.questioned_items(), None);
}
