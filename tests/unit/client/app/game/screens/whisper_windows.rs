//! Unit tests of `src/client/app/src/game/screens/whisper_windows.rs`; compiled into that module as its `tests` child.
//! They drive the windows of both themes the way the player does: with the pointer and the keyboard.

use hyunasf_assets::formats::code_page::CodePage;
use hyunasf_assets::formats::interface_texts::InterfaceTexts;
use hyunasf_ui::{ContentMeasurer, InterfaceSurface, PaintContent, PointerButton, ScreenHandle, ScreenView};

use super::*;
use crate::game::screens::{whisper_letters_screen, whisper_screen};
use crate::interface_theme::ThemeLibrary;

/// Sizes for texts and pictures without a renderer: enough for parts to get places.
struct RoughSizes;

impl ContentMeasurer for RoughSizes {
    fn text_size(&self, text: &str, size_pixels: f32) -> [f32; 2] {
        [text.chars().count() as f32 * size_pixels * 0.5, size_pixels]
    }

    fn picture_size(&self, _path: &str) -> Option<[f32; 2]> {
        Some([16.0, 16.0])
    }
}

const SURFACE: InterfaceSurface = InterfaceSurface { viewport_size: [1280.0, 800.0], scale: 1.0 };
/// The themes with whisper windows of their own; the others borrow the modern ones.
const THEME_NAMES: [&str; 2] = ["classic", "modern"];

struct Player {
    host: InterfaceHost,
    whispers: WhisperWindows,
    now: f64,
}

impl Player {
    fn new(theme_name: &str) -> Self {
        let mut texts = InterfaceTexts::default();
        texts.add_file("CANNOT_WHISPER_NOT_LOGON\t%s yok\tSA\r\nCANNOT_WHISPER_DEST_REFUSE\t%s istemiyor\tSA\r\nCANNOT_WHISPER_SELF_REFUSE\tsen istemiyorsun\tSNA\r\nRECEIVE_MESSAGE\t%s mesaj yolladi\r\n".as_bytes(), CodePage::Windows1254);
        let mut host = InterfaceHost::new(ThemeLibrary::discover().unwrap().theme_directory(theme_name), texts);
        let mut whispers = WhisperWindows::open(&mut host).unwrap();
        whispers.begin_stay(&mut host, "hero");
        let mut player = Self { host, whispers, now: 100.0 };
        player.look();
        player
    }

    /// One frame: what the player did is acted on, then everything is placed.
    fn look(&mut self) -> Vec<WhisperRequest> {
        let events = self.host.desktop.take_events();
        let requests = events.iter().filter_map(|event| self.whispers.handle_event(&mut self.host, event, self.now)).collect();
        self.whispers.update(&mut self.host, self.now);
        self.host.desktop.layout(SURFACE, &RoughSizes);
        requests
    }

    fn receive(&mut self, kind: WhisperKind, name: &str, text: &str) -> Option<WhisperRequest> {
        let notice = WhisperNotice { kind, partner_name: name.to_owned(), text: text.as_bytes().to_vec(), has_marks: false };
        let request = self.whispers.receive(&mut self.host, &notice, text);
        self.look();
        request
    }

    /// The shown screens that have the part `id`, back to front.
    fn screens_with(&self, id: &str) -> Vec<(ScreenHandle, &ScreenView)> {
        self.host.desktop.shown_screens().filter(|(_, view)| view.structure().find(id).is_some()).collect()
    }

    fn window_count(&self) -> usize {
        self.screens_with(whisper_screen::WINDOW_ID).len()
    }

    fn front_window(&self) -> &ScreenView {
        self.screens_with(whisper_screen::WINDOW_ID).last().expect("a window is open").1
    }

    fn drawn_texts(view: &ScreenView) -> Vec<String> {
        view.paint(&RoughSizes).into_iter().filter_map(|step| if let PaintContent::Text { text, .. } = step.content { Some(text) } else { None }).collect()
    }

    fn press_at(&mut self, point: [f32; 2]) {
        self.host.desktop.pointer_moved(Some(point));
        self.host.desktop.pointer_button_changed(PointerButton::Primary, true);
        self.host.desktop.pointer_button_changed(PointerButton::Primary, false);
    }

    /// Clicks the part `id` of the window in front.
    fn click(&mut self, id: &str) -> Vec<WhisperRequest> {
        let view = self.front_window();
        let rectangle = view.rectangle(view.structure().find(id).unwrap());
        self.press_at([rectangle.left + rectangle.width * 0.5, rectangle.top + rectangle.height * 0.5]);
        self.look()
    }

    fn click_letter(&mut self, number: usize) {
        let (_, view) = self.screens_with(whisper_letters_screen::LETTERS_ID)[0];
        let structure = view.structure();
        let list = structure.element(structure.find(whisper_letters_screen::LETTERS_ID).unwrap());
        let row = list.children.iter().find(|child| structure.element(**child).list_row == Some(number)).expect("the letter is there");
        let rectangle = view.rectangle(*row);
        self.press_at([rectangle.left + rectangle.width * 0.5, rectangle.top + 16.0]);
        self.look();
    }

    fn type_and_enter(&mut self, text: &str) -> Vec<WhisperRequest> {
        self.host.desktop.text_typed(text);
        self.host.desktop.enter_pressed();
        self.look()
    }
}

fn sent(name: &str, text: &str) -> WhisperRequest {
    WhisperRequest::Send { name: name.to_owned(), text: text.to_owned() }
}

fn announced(text: &str) -> Option<WhisperRequest> {
    Some(WhisperRequest::Announce { text: text.to_owned() })
}

#[test]
fn a_whisper_brings_a_letter_that_opens_its_conversation() {
    for theme_name in THEME_NAMES {
        let mut player = Player::new(theme_name);
        assert_eq!(player.receive(WhisperKind::Message, "Cabbar", "selam"), announced("Cabbar mesaj yolladi"), "{theme_name}");
        assert_eq!(player.receive(WhisperKind::Message, "Cabbar", "orada mısın"), None, "the letter is there already");
        assert_eq!(player.window_count(), 0, "{theme_name}");
        player.click_letter(0);
        assert_eq!(player.window_count(), 1, "{theme_name}");
        assert!(player.screens_with(whisper_letters_screen::LETTERS_ID).is_empty(), "the letter is gone");
        let drawn = Player::drawn_texts(player.front_window());
        for text in ["Cabbar", "Cabbar : selam", "Cabbar : orada mısın"] {
            assert!(drawn.iter().any(|drawn| drawn == text), "{theme_name}: {text} in {drawn:?}");
        }
        // The keyboard is in the answer already.
        assert_eq!(player.type_and_enter("buradayım"), [sent("Cabbar", "buradayım")], "{theme_name}");
        assert!(Player::drawn_texts(player.front_window()).contains(&"hero : buradayım".to_owned()), "the server does not send it back");
        assert_eq!(player.type_and_enter(""), [], "the input is empty again");
    }
}

#[test]
fn the_newest_letter_is_on_top_and_an_unread_one_blinks() {
    for theme_name in THEME_NAMES {
        let mut player = Player::new(theme_name);
        player.receive(WhisperKind::Message, "Cabbar", "1");
        player.receive(WhisperKind::GameMasterMessage, "Nazire", "2");
        let blinks = |player: &Player| {
            let structure = player.screens_with(whisper_letters_screen::LETTERS_ID)[0].1.structure();
            structure.list_rows(structure.find(whisper_letters_screen::LETTERS_ID).unwrap()).iter().map(|row| row.classes.join(" ")).collect::<Vec<_>>()
        };
        assert_eq!(blinks(&player), ["unread game-master", "unread"], "{theme_name}");
        player.now += 0.5;
        player.look();
        assert_eq!(blinks(&player), ["unread blink game-master", "unread blink"], "{theme_name}");
        player.click_letter(0);
        assert_eq!(player.whispers.windows[0].partner_name(), Some("Nazire"));
        assert_eq!(blinks(&player), ["unread blink"]);
    }
}

#[test]
fn every_conversation_has_a_window_of_its_own_and_a_freed_one_is_used_again() {
    for theme_name in THEME_NAMES {
        let mut player = Player::new(theme_name);
        for name in ["Cabbar", "Nazire", "cabbar"] {
            player.whispers.whisper_to(&mut player.host, name, None, player.now);
        }
        player.look();
        assert_eq!(player.window_count(), 2, "{theme_name}: a name is the same in any case");
        assert_eq!(player.type_and_enter("selam"), [sent("Cabbar", "selam")], "the window that was asked for again is the one typed into");
        player.click(whisper_screen::CLOSE_ID);
        assert_eq!(player.window_count(), 1);
        player.whispers.whisper_to(&mut player.host, "Omer", None, player.now);
        assert_eq!((player.window_count(), player.whispers.windows.len()), (2, 2), "{theme_name}");
        assert!(!Player::drawn_texts(player.front_window()).iter().any(|text| text.contains("selam")), "nothing of the last talk is left in it");
    }
}

#[test]
fn what_is_typed_after_a_whisper_of_the_chat_line_goes_to_the_same_player() {
    for theme_name in THEME_NAMES {
        let mut player = Player::new(theme_name);
        assert_eq!(player.whispers.whisper_to(&mut player.host, "Cabbar", Some("selam"), player.now), Some(sent("Cabbar", "selam")));
        assert_eq!(player.type_and_enter("gelir misin"), [sent("Cabbar", "gelir misin")], "{theme_name}: not said to everybody");
    }
}

#[test]
fn putting_a_window_away_keeps_the_talk_and_closing_it_ends_it() {
    for theme_name in THEME_NAMES {
        let mut player = Player::new(theme_name);
        player.whispers.whisper_to(&mut player.host, "Cabbar", Some("selam"), player.now);
        player.look();
        player.click(whisper_screen::MINIMIZE_ID);
        assert_eq!(player.window_count(), 0, "{theme_name}");
        player.click_letter(0);
        assert!(Player::drawn_texts(player.front_window()).contains(&"hero : selam".to_owned()), "{theme_name}");
        // The Escape key puts it away, too.
        assert!(player.host.desktop.escape_pressed());
        player.look();
        assert_eq!((player.window_count(), player.whispers.whispers.letters().count()), (0, 1));
        player.click_letter(0);
        player.click(whisper_screen::CLOSE_ID);
        assert_eq!((player.window_count(), player.whispers.whispers.letters().count()), (0, 0), "{theme_name}");
        assert!(player.whispers.whispers.conversation("Cabbar").is_none());
    }
}

#[test]
fn a_refusal_stands_in_the_conversation_and_announces_nobody() {
    let mut player = Player::new("modern");
    player.whispers.whisper_to(&mut player.host, "Cabbar", Some("selam"), player.now);
    for (kind, text) in [(WhisperKind::NotInGame, "Cabbar yok"), (WhisperKind::RefusedByPartner, "Cabbar istemiyor"), (WhisperKind::RefusedByOneself, "sen istemiyorsun")] {
        assert_eq!(player.receive(kind, "Cabbar", ""), None);
        assert_eq!(player.whispers.whispers.conversation("Cabbar").unwrap().lines.back(), Some(&WhisperLine::system(text)));
        assert!(Player::drawn_texts(player.front_window()).contains(&text.to_owned()));
    }
    // One that comes after the window was closed is a letter, but nobody sent a message.
    player.click(whisper_screen::CLOSE_ID);
    assert_eq!(player.receive(WhisperKind::NotInGame, "Cabbar", ""), None);
    assert_eq!(player.whispers.whispers.letters().count(), 1);
}

#[test]
fn a_window_without_anybody_asks_for_a_name() {
    for theme_name in THEME_NAMES {
        let mut player = Player::new(theme_name);
        player.whispers.open_unaddressed(&mut player.host);
        player.whispers.open_unaddressed(&mut player.host);
        player.look();
        assert_eq!(player.window_count(), 1, "{theme_name}: one is enough");
        assert_eq!(player.type_and_enter("Şahin"), announced("Şahin yok").as_slice(), "{theme_name}: nobody can have that name");
        player.host.desktop.edit_key_pressed(hyunasf_ui::TextEditKey::Home);
        for _ in 0..5 {
            player.host.desktop.edit_key_pressed(hyunasf_ui::TextEditKey::Delete);
        }
        player.host.desktop.text_typed("Cabbar");
        assert_eq!(player.click(whisper_screen::ACCEPT_ID), [], "{theme_name}");
        assert_eq!(player.type_and_enter("selam"), [sent("Cabbar", "selam")], "{theme_name}: the keyboard went on to the text");
        // Asking for the same one again finds its window.
        player.whispers.open_unaddressed(&mut player.host);
        player.look();
        player.type_and_enter("CABBAR");
        assert_eq!(player.window_count(), 1, "{theme_name}");
        // A blank name closes the window.
        player.whispers.open_unaddressed(&mut player.host);
        player.look();
        player.type_and_enter("  ");
        assert_eq!(player.window_count(), 1, "{theme_name}");
    }
}

#[test]
fn nobody_whispers_to_itself() {
    let mut player = Player::new("modern");
    assert_eq!(player.whispers.whisper_to(&mut player.host, "HERO", Some("selam"), player.now), None);
    assert_eq!(player.window_count(), 0);
}

#[test]
fn a_whisper_that_would_end_the_connection_is_held_back_and_stays_typed() {
    let mut player = Player::new("modern");
    player.whispers.whisper_to(&mut player.host, "Cabbar", None, player.now);
    player.look();
    for number in 0..9 {
        assert_eq!(player.type_and_enter(&number.to_string()).len(), 1);
    }
    assert_eq!(player.type_and_enter("on"), []);
    assert_eq!(player.whispers.whispers.conversation("Cabbar").unwrap().lines.back(), Some(&WhisperLine::system(TOO_FAST_LINE)));
    player.now += 10.0;
    assert_eq!(player.type_and_enter(""), [sent("Cabbar", "on")]);
}

#[test]
fn conversations_come_along_to_another_place_but_not_to_another_character() {
    let mut player = Player::new("modern");
    player.whispers.whisper_to(&mut player.host, "Cabbar", Some("selam"), player.now);
    player.whispers.begin_stay(&mut player.host, "hero");
    assert_eq!(player.window_count(), 1);
    player.whispers.begin_stay(&mut player.host, "other");
    assert_eq!((player.window_count(), player.whispers.whispers.conversation("Cabbar")), (0, None));
}

#[test]
fn another_theme_shows_the_same_conversations_and_what_was_typed() {
    let mut player = Player::new("modern");
    player.receive(WhisperKind::Message, "Nazire", "hey");
    player.whispers.whisper_to(&mut player.host, "Cabbar", Some("selam"), player.now);
    player.look();
    player.host.desktop.text_typed("yarım");
    player.look();
    player.host.set_theme_directory(ThemeLibrary::discover().unwrap().theme_directory("classic")).unwrap();
    player.whispers.refresh(&mut player.host);
    player.look();
    let drawn = Player::drawn_texts(player.front_window());
    for text in ["Cabbar", "hero : selam", "yarım"] {
        assert!(drawn.iter().any(|drawn| drawn == text), "{text} in {drawn:?}");
    }
    assert_eq!(player.screens_with(whisper_letters_screen::LETTERS_ID).len(), 1);
}
