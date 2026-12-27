//! Unit tests of `src/client/app/src/game/screens/shop_question.rs`; compiled into that module as its `tests` child.

use hyunasf_assets::formats::code_page::CodePage;
use hyunasf_assets::formats::interface_texts::InterfaceTexts;
use hyunasf_ui::PointerButton;

use super::*;
use crate::interface_theme::ThemeLibrary;

const SALE: Deal = Deal::Sell { item: QuestionedItem { cell: 4, vnum: 27001, count: 20 }, count: 5 };
const POTIONS: DealTerms<'static> = DealTerms { item_name: "İksir", count: 5, price: 12_500, cheque: 0 };

fn modern_question() -> (InterfaceHost, ShopQuestion) {
    let mut texts = InterfaceTexts::default();
    texts.add_file("DO_YOU_BUY_ITEM1\tal %s %s\nDO_YOU_BUY_ITEM2\tal %s %s %s\nDO_YOU_BUY_ITEM3\tal %s won %s yang %s\nDO_YOU_BUY_ITEM4\tal %s %s won %s yang %s\nDO_YOU_SELL_ITEM1\tsat %s %s\nDO_YOU_SELL_ITEM2\tsat %s %s %s\n".as_bytes(), CodePage::for_language_code("tr"));
    let mut host = InterfaceHost::new(ThemeLibrary::discover().unwrap().theme_directory("modern"), texts);
    let question = ShopQuestion::open(&mut host).unwrap();
    (host, question)
}

fn press(host: &mut InterfaceHost, question: &mut ShopQuestion, button_id: &str) -> Option<Deal> {
    let (screen, view) = host.desktop.shown_screens().last().expect("the question is open");
    let button = view.structure().find(button_id).unwrap();
    question.handle_event(host, &InterfaceEvent::ButtonClicked { screen, button })
}

#[test]
fn the_question_names_the_item_the_count_and_the_price() {
    let (mut host, mut question) = modern_question();
    let single = DealTerms { count: 1, ..POTIONS };
    let buying = Deal::Buy { cell: 3 };
    let cases = [
        (buying, single, "al İksir 12.500"),
        (buying, POTIONS, "al İksir 5 12.500"),
        (buying, DealTerms { cheque: 2, ..single }, "al İksir won 2 yang 12.500"),
        (buying, DealTerms { cheque: 2, ..POTIONS }, "al İksir 5 won 2 yang 12.500"),
        (SALE, single, "sat İksir 12.500"),
        (SALE, POTIONS, "sat İksir 5 12.500"),
    ];
    for (deal, terms, message) in cases {
        question.ask(&mut host, deal, terms);
        assert_eq!((question.message(), question.asked_deal()), (Some(message), Some(deal)));
    }
}

#[test]
fn only_a_yes_makes_the_deal() {
    let (mut host, mut question) = modern_question();
    question.ask(&mut host, SALE, POTIONS);
    assert_eq!(press(&mut host, &mut question, "accept"), Some(SALE));
    question.ask(&mut host, SALE, POTIONS);
    assert_eq!(press(&mut host, &mut question, "cancel"), None);
    question.ask(&mut host, SALE, POTIONS);
    assert!(host.desktop.escape_pressed());
    for event in host.desktop.take_events() {
        assert_eq!(question.handle_event(&mut host, &event), None);
    }
    assert_eq!(question.asked_deal(), None, "every answer ends the question");
    question.ask(&mut host, SALE, POTIONS);
    question.withdraw(&mut host);
    assert_eq!((question.asked_deal(), host.desktop.shown_screens().count()), (None, 0));
    assert!(!host.desktop.pointer_button_changed(PointerButton::Primary, true));
}
