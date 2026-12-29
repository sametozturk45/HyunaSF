//! Unit tests of `src/client/app/src/game/screens/party_question.rs`; compiled into that module as its `tests` child.

use hyunasf_assets::formats::code_page::CodePage;
use hyunasf_assets::formats::interface_texts::InterfaceTexts;

use super::*;
use crate::interface_theme::ThemeLibrary;

const INVITATION: AskedAboutParty = AskedAboutParty::Invitation { leader_vid: 7 };
const WISH: AskedAboutParty = AskedAboutParty::WishToJoin { vid: 8 };

fn question() -> (InterfaceHost, PartyQuestion) {
    let mut texts = InterfaceTexts::default();
    texts.add_file("PARTY_DO_YOU_JOIN\t seni davet etti.\nPARTY_DO_YOU_ACCEPT\t katılmak istiyor.\n".as_bytes(), CodePage::Windows1254);
    let mut host = InterfaceHost::new(ThemeLibrary::discover().unwrap().theme_directory("modern"), texts);
    let question = PartyQuestion::open(&mut host).unwrap();
    (host, question)
}

fn click(host: &InterfaceHost, button_id: &str) -> InterfaceEvent {
    let screen = host.desktop.shown_screens().next().unwrap().0;
    InterfaceEvent::ButtonClicked { screen, button: host.desktop.view(screen).unwrap().structure().find(button_id).unwrap() }
}

#[test]
fn the_answer_says_what_was_asked() {
    for (button_id, is_accepted) in [("accept", true), ("cancel", false)] {
        let (mut host, mut question) = question();
        assert_eq!(question.ask(&mut host, INVITATION, "Cabbar", 0.0), None);
        assert_eq!(question.message(), Some("Cabbar seni davet etti."));
        let event = click(&host, button_id);
        assert_eq!(question.handle_event(&mut host, &event), Some(PartyAnswer { asked: INVITATION, is_accepted }));
        assert_eq!(question.message(), None);
    }
}

#[test]
fn a_newer_question_refuses_the_older_one() {
    let (mut host, mut question) = question();
    question.ask(&mut host, INVITATION, "Cabbar", 0.0);
    assert_eq!(question.ask(&mut host, INVITATION, "Cabbar", 1.0), None, "the same one again");
    assert_eq!(question.ask(&mut host, WISH, "Ayşe", 2.0), Some(PartyAnswer { asked: INVITATION, is_accepted: false }));
    assert_eq!(question.message(), Some("Ayşe katılmak istiyor."));
}

#[test]
fn nobody_is_asked_longer_than_the_server_waits() {
    let (mut host, mut question) = question();
    question.ask(&mut host, WISH, "Ayşe", 5.0);
    question.update(&mut host, 14.9);
    assert!(question.message().is_some() && question.dialog.is_shown(&host));
    question.update(&mut host, 15.0);
    assert!(question.message().is_none() && !question.dialog.is_shown(&host));
}
