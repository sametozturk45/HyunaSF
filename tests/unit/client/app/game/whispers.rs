//! Unit tests of `src/client/app/src/game/whispers.rs`; compiled into that module as its `tests` child.

use super::*;

fn said(name: &str, text: &str) -> WhisperLine {
    WhisperLine::said(Voice::Player, name, text)
}

fn letters(whispers: &Whispers) -> Vec<(&str, bool)> {
    whispers.letters().map(|conversation| (conversation.partner_name.as_str(), conversation.is_unread)).collect()
}

fn texts(whispers: &Whispers, name: &str) -> Vec<String> {
    whispers.conversation(name).map(|conversation| conversation.lines.iter().map(|line| line.text.clone()).collect()).unwrap_or_default()
}

#[test]
fn the_first_whisper_of_somebody_makes_a_letter_and_the_next_ones_join_it() {
    let mut whispers = Whispers::default();
    assert!(whispers.receive("Cabbar", said("Cabbar", "selam")));
    assert!(!whispers.receive("cabbar", said("cabbar", "orada mısın")), "the case of a name does not matter");
    assert!(whispers.receive("Nazire", said("Nazire", "hey")));
    assert_eq!(letters(&whispers), [("Nazire", true), ("cabbar", true)], "the newest letter first");
    assert_eq!(texts(&whispers, "Cabbar"), ["Cabbar : selam", "cabbar : orada mısın"]);
}

#[test]
fn an_open_conversation_is_no_letter_and_nothing_in_it_is_unread() {
    let mut whispers = Whispers::default();
    whispers.receive("Cabbar", said("Cabbar", "selam"));
    assert_eq!(whispers.open("CABBAR").lines.len(), 1);
    assert!(!whispers.receive("Cabbar", said("Cabbar", "naber")));
    assert_eq!(letters(&whispers), []);
    whispers.minimize("Cabbar");
    assert_eq!(letters(&whispers), [("Cabbar", false)]);
    whispers.receive("Cabbar", said("Cabbar", "?"));
    assert_eq!(letters(&whispers), [("Cabbar", true)]);
    assert_eq!(texts(&whispers, "Cabbar").len(), 3, "putting the window away keeps the lines");
}

#[test]
fn a_closed_conversation_is_forgotten() {
    let mut whispers = Whispers::default();
    whispers.open("Cabbar");
    whispers.add_line("Cabbar", said("hero", "selam"));
    whispers.close("cabbar");
    assert!(whispers.conversation("Cabbar").is_none());
    assert_eq!(whispers.open("Cabbar").lines.len(), 0);
}

#[test]
fn a_game_master_stays_marked_after_the_conversation_was_closed() {
    let mut whispers = Whispers::default();
    whispers.receive("[GM]Ana", WhisperLine::said(Voice::GameMaster, "[GM]Ana", "merhaba"));
    assert!(whispers.conversation("[GM]Ana").unwrap().is_with_game_master);
    whispers.close("[GM]Ana");
    assert!(whispers.open("[gm]ana").is_with_game_master);
    assert!(!whispers.open("Cabbar").is_with_game_master);
}

#[test]
fn a_refusal_does_not_rewrite_the_name() {
    let mut whispers = Whispers::default();
    whispers.receive("Cabbar", said("Cabbar", "selam"));
    whispers.receive("CABBAR", WhisperLine::system("CABBAR bağlı değil."));
    assert_eq!(whispers.conversation("cabbar").unwrap().partner_name, "Cabbar");
}

#[test]
fn a_conversation_keeps_its_newest_lines() {
    let mut whispers = Whispers::default();
    for number in 0..MAXIMUM_LINE_COUNT + 3 {
        whispers.add_line("Cabbar", WhisperLine::system(number.to_string()));
    }
    let texts = texts(&whispers, "Cabbar");
    assert_eq!((texts.len(), texts[0].as_str()), (MAXIMUM_LINE_COUNT, "3"));
}

#[test]
fn markup_is_taken_out_and_what_it_marks_stays() {
    assert_eq!(without_markup("|cfff1e6c0|Hitem:13:0:0|h[Kılıç+3]|h|r satılık"), "[Kılıç+3] satılık");
    assert_eq!(without_markup("a||b |x c|"), "a|b |x c|");
    assert_eq!(without_markup("|cçok kısa"), "çok kısa", "no color follows: only the mark goes");
    assert_eq!(without_markup("|Hkopuk"), "");
}

#[test]
fn only_names_a_character_can_have_are_asked_for() {
    for name in ["Cabbar", "[GM]Ana", "a1"] {
        assert!(is_possible_name(name), "{name}");
    }
    for name in ["", "iki kelime", "Şahin", "AAAAAAAAAAAAAAAAAAAAAAAAA"] {
        assert!(!is_possible_name(name), "{name}");
    }
}

#[test]
fn a_wider_window_takes_longer_lines() {
    assert_eq!(typed_length_limit(280.0), 87);
    assert_eq!(typed_length_limit(400.0), 147);
    assert_eq!(typed_length_limit(800.0), 230);
    assert_eq!(typed_length_limit(0.0), 1);
}

#[test]
fn the_tenth_whisper_within_the_time_of_the_server_is_held_back() {
    let mut pace = WhisperPace::default();
    assert!((0..9).all(|number| pace.allows(f64::from(number) * 0.1)));
    assert!(!pace.allows(5.5));
    assert!(pace.allows(6.0), "the first one is old enough by then");
    assert!(!pace.allows(6.0));
}
