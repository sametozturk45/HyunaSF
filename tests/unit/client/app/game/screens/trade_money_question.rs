//! Unit tests of `src/client/app/src/game/screens/trade_money_question.rs`; compiled into that module as its `tests` child.

use hyunasf_assets::formats::interface_texts::InterfaceTexts;

use super::*;
use crate::interface_theme::ThemeLibrary;

fn question() -> (InterfaceHost, TradeMoneyQuestion) {
    let mut host = InterfaceHost::new(ThemeLibrary::discover().unwrap().theme_directory("modern"), InterfaceTexts::default());
    let question = TradeMoneyQuestion::open(&mut host).unwrap();
    (host, question)
}

fn answers(host: &mut InterfaceHost, question: &mut TradeMoneyQuestion) -> Vec<(Currency, i64)> {
    host.desktop.take_events().iter().filter_map(|event| question.handle_event(host, event)).collect()
}

#[test]
fn it_takes_as_much_as_the_purse_holds() {
    let (mut host, mut question) = question();
    for (typed, expected) in [("1250000", 1_250_000), ("9999999999", 2_000_000_000)] {
        question.ask(&mut host, Currency::Gold, 2_000_000_000);
        host.desktop.text_typed(typed);
        host.desktop.enter_pressed();
        assert_eq!(answers(&mut host, &mut question), [(Currency::Gold, expected)], "{typed}");
        assert_eq!(question.asked_currency(), None);
    }
}

#[test]
fn enter_without_a_number_and_escape_lay_nothing_down() {
    let (mut host, mut question) = question();
    question.ask(&mut host, Currency::Gem, 50);
    assert_eq!(question.asked_currency(), Some(Currency::Gem));
    host.desktop.enter_pressed();
    assert_eq!((answers(&mut host, &mut question), question.asked_currency()), (vec![], None));
    question.ask(&mut host, Currency::Cheque, 50);
    host.desktop.text_typed("5");
    host.desktop.escape_pressed();
    assert_eq!((answers(&mut host, &mut question), question.asked_currency()), (vec![], None));
}
