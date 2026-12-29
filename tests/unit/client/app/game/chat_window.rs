//! Unit tests of `src/client/app/src/game/chat_window.rs`; compiled into that module as its `tests` child.

use super::*;

fn line(text: &str, received_at: f64) -> ChatLine {
    ChatLine { kind: CHAT_TYPE_TALKING as u8, text: text.to_owned(), received_at }
}

fn say(mode: ChatMode, text: &str) -> TypedLine {
    TypedLine::Say { mode, text: text.to_owned() }
}

#[test]
fn the_first_letter_of_a_line_says_whom_it_is_for_and_is_not_sent() {
    assert_eq!(TypedLine::read("selam"), say(ChatMode::Normal, "selam"));
    assert_eq!(TypedLine::read("#grup"), say(ChatMode::Party, "grup"));
    assert_eq!(TypedLine::read("%lonca"), say(ChatMode::Guild, "lonca"));
    assert_eq!(TypedLine::read("!satılık"), say(ChatMode::Shout, "satılık"));
    // A mark further back is a letter like any other, and a command is ordinary talk to the client.
    assert_eq!(TypedLine::read("%50 #1!"), say(ChatMode::Guild, "50 #1!"));
    assert_eq!(TypedLine::read("/ride"), say(ChatMode::Normal, "/ride"));
    for nothing in ["", "   ", "#", "%", "! "] {
        assert_eq!(TypedLine::read(nothing), TypedLine::Nothing, "{nothing:?}");
    }
}

#[test]
fn a_line_can_be_a_whisper_to_one_player() {
    let whisper = |name: &str, text: Option<&str>| TypedLine::Whisper { name: name.to_owned(), text: text.map(str::to_owned) };
    assert_eq!(TypedLine::read("/w Cabbar selam, nasılsın"), whisper("Cabbar", Some("selam, nasılsın")));
    assert_eq!(TypedLine::read("/w  Cabbar  "), whisper("Cabbar", None));
    assert_eq!(TypedLine::read("/w"), whisper("", None));
    assert_eq!(TypedLine::read("/wiki"), say(ChatMode::Normal, "/wiki"), "a longer command is another one");
    assert_eq!(TypedLine::read("#/w Cabbar"), say(ChatMode::Party, "/w Cabbar"));
}

#[test]
fn the_mode_button_goes_around_through_every_mode() {
    let mut mode = ChatMode::default();
    let seen: Vec<(String, u8)> = (0..5).map(|_| {
        let current = (mode.starting_text(), mode.chat_kind());
        mode = mode.next();
        current
    }).collect();
    assert_eq!(seen, [(String::new(), 0), ("#".to_owned(), 3), ("%".to_owned(), 4), ("!".to_owned(), 6), (String::new(), 0)]);
}

#[test]
fn the_newest_five_lines_are_shown_for_five_seconds_and_then_fade() {
    let lines: Vec<ChatLine> = (0..7).map(|number| line(&number.to_string(), 100.0)).collect();
    let shown = |now: f64| -> Vec<(String, u8)> { recent_lines(lines.iter().rev(), now).into_iter().map(|(line, opacity)| (line.text.clone(), opacity)).collect() };
    // All came at once: the two too many fade from the moment the others arrived.
    assert_eq!(shown(100.0).iter().map(|(_, opacity)| *opacity).collect::<Vec<_>>(), [255; 7]);
    let texts = |now: f64| shown(now).into_iter().map(|(text, _)| text).collect::<Vec<_>>();
    assert_eq!(texts(101.0), ["6", "5", "4", "3", "2"]);
    assert_eq!(shown(104.9).first().map(|(_, opacity)| *opacity), Some(255));
    // Ten of the old client's frames into the fade 0.9^10 is left.
    assert_eq!(shown(105.0 + 10.0 / 60.0).iter().map(|(_, opacity)| *opacity).collect::<Vec<_>>(), [89; 5]);
    assert!(shown(105.5).is_empty());
}

#[test]
fn an_old_line_goes_before_a_newer_one() {
    let lines = [line("old", 0.0), line("new", 4.0)];
    assert_eq!(recent_lines(lines.iter().rev(), 6.0).into_iter().map(|(line, _)| line.text.as_str()).collect::<Vec<_>>(), ["new"]);
}

#[test]
fn every_kind_of_line_has_the_old_clients_color() {
    let colors: Vec<[u8; 3]> = [CHAT_TYPE_TALKING, CHAT_TYPE_INFO, CHAT_TYPE_PARTY, CHAT_TYPE_GUILD, CHAT_TYPE_SHOUT].into_iter().map(|kind| line_color(kind as u8)).collect();
    assert_eq!(colors, [[255, 255, 255], [255, 200, 200], [0, 255, 228], [253, 255, 124], [167, 255, 212]]);
}
