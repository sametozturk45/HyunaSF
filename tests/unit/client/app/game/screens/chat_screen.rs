//! Unit tests of `src/client/app/src/game/screens/chat_screen.rs`; compiled into that module as its `tests` child.

use hyunasf_assets::formats::interface_texts::InterfaceTexts;
use hyunasf_ui::{ContentMeasurer, InterfaceSurface, PaintContent, PointerButton, TextEditKey};

use super::*;
use crate::interface_theme::ThemeLibrary;

/// Sizes for texts and pictures without a renderer: enough for parts to get places.
struct RoughSizes;

impl ContentMeasurer for RoughSizes {
    fn text_size(&self, text: &str, size_pixels: f32) -> [f32; 2] {
        [text.chars().count() as f32 * size_pixels * 0.5, size_pixels]
    }

    fn picture_size(&self, _path: &str) -> Option<[f32; 2]> {
        Some([24.0, 17.0])
    }
}

const SURFACE: InterfaceSurface = InterfaceSurface { viewport_size: [1280.0, 800.0], scale: 1.0 };
/// The themes with a chat of their own; the others borrow the modern one.
const THEME_NAMES: [&str; 2] = ["classic", "modern"];

fn chat(theme_name: &str) -> (InterfaceHost, ChatScreen) {
    let mut host = InterfaceHost::new(ThemeLibrary::discover().unwrap().theme_directory(theme_name), InterfaceTexts::default());
    let chat = ChatScreen::open(&mut host).unwrap();
    (host, chat)
}

fn lines(count: usize) -> Vec<ChatLine> {
    (0..count).map(|number| ChatLine { kind: 0, text: format!("satır {number}"), received_at: 10.0 }).collect()
}

fn drawn_texts(host: &mut InterfaceHost, chat: &ChatScreen) -> Vec<String> {
    host.desktop.layout(SURFACE, &RoughSizes);
    host.desktop.view(chat.handle).unwrap().paint(&RoughSizes).into_iter().filter_map(|command| if let PaintContent::Text { text, .. } = command.content { Some(text) } else { None }).collect()
}

/// What the logic makes of everything the user did since the last look.
fn requests(host: &mut InterfaceHost, chat: &mut ChatScreen, now: f64) -> Vec<ChatRequest> {
    host.desktop.take_events().iter().filter_map(|event| chat.handle_event(host, event, now)).collect()
}

fn type_and_send(host: &mut InterfaceHost, chat: &mut ChatScreen, text: &str, now: f64) -> Vec<ChatRequest> {
    host.desktop.text_typed(text);
    host.desktop.enter_pressed();
    requests(host, chat, now)
}

fn center_of(host: &InterfaceHost, chat: &ChatScreen, id: &str) -> [f32; 2] {
    let view = host.desktop.view(chat.handle).unwrap();
    let rectangle = view.rectangle(view.structure().find(id).unwrap());
    [rectangle.left + rectangle.width * 0.5, rectangle.top + rectangle.height * 0.5]
}

fn click(host: &mut InterfaceHost, chat: &ChatScreen, id: &str) {
    host.desktop.layout(SURFACE, &RoughSizes);
    host.desktop.pointer_moved(Some(center_of(host, chat, id)));
    host.desktop.pointer_button_changed(PointerButton::Primary, true);
    host.desktop.pointer_button_changed(PointerButton::Primary, false);
}

fn say(mode: ChatMode, text: &str) -> ChatRequest {
    ChatRequest::Say { mode, text: text.to_owned() }
}

#[test]
fn new_lines_show_over_the_world_let_the_pointer_through_and_go() {
    for theme_name in THEME_NAMES {
        let (mut host, mut chat) = chat(theme_name);
        let lines = lines(3);
        chat.show_lines(&mut host, lines.iter(), 1, 10.0);
        assert_eq!(drawn_texts(&mut host, &chat), ["satır 0", "satır 1", "satır 2"], "{theme_name}");
        assert!(!host.desktop.pointer_moved(Some(center_of(&host, &chat, RECENT_LIST_ID))), "{theme_name}: the world gets the pointer");
        chat.show_lines(&mut host, lines.iter(), 1, 16.0);
        assert_eq!(drawn_texts(&mut host, &chat), Vec::<String>::new(), "{theme_name}");
        // The window for typing has them all.
        chat.start_typing(&mut host);
        chat.show_lines(&mut host, lines.iter(), 1, 16.0);
        assert!(drawn_texts(&mut host, &chat).contains(&"satır 2".to_owned()), "{theme_name}");
        assert!(host.desktop.pointer_moved(Some(center_of(&host, &chat, LINES_LIST_ID))), "{theme_name}: the window keeps the pointer");
    }
}

#[test]
fn the_arrow_keys_move_the_caret_and_letters_go_where_it_stands() {
    let (mut host, mut chat) = chat("classic");
    chat.start_typing(&mut host);
    host.desktop.text_typed("mrhaba");
    for _ in 0..5 {
        host.desktop.edit_key_pressed(TextEditKey::Left);
    }
    host.desktop.text_typed("e");
    host.desktop.edit_key_pressed(TextEditKey::Right);
    host.desktop.edit_key_pressed(TextEditKey::Delete);
    assert_eq!(chat.typed_text(&host), "meraba");
    assert!(chat.summary(&host).contains("imleç 3"), "{}", chat.summary(&host));
}

#[test]
fn a_sent_line_leaves_the_window_open_and_an_empty_one_closes_it() {
    for theme_name in THEME_NAMES {
        let (mut host, mut chat) = chat(theme_name);
        chat.start_typing(&mut host);
        assert_eq!(type_and_send(&mut host, &mut chat, "selam", 0.0), [say(ChatMode::Normal, "selam")], "{theme_name}");
        assert!(chat.is_typing() && chat.has_keyboard(&host) && chat.typed_text(&host).is_empty(), "{theme_name}");
        // The arrow keys bring the sent line back and the empty one after it.
        chat.show_older_line(&mut host);
        assert_eq!(chat.typed_text(&host), "selam", "{theme_name}");
        chat.show_newer_line(&mut host);
        assert_eq!(chat.typed_text(&host), "", "{theme_name}");
        assert_eq!(type_and_send(&mut host, &mut chat, "", 0.0), [], "{theme_name}");
        assert!(!chat.is_typing() && !host.desktop.holds_keyboard(), "{theme_name}");
        // The send button is the Enter key.
        chat.start_typing(&mut host);
        host.desktop.text_typed("yine");
        click(&mut host, &chat, SEND_BUTTON_ID);
        assert_eq!(requests(&mut host, &mut chat, 0.0), [say(ChatMode::Normal, "yine")], "{theme_name}");
    }
}

#[test]
fn the_mode_button_puts_its_mark_into_the_input_and_the_chat_keeps_the_keyboard() {
    for theme_name in THEME_NAMES {
        let (mut host, mut chat) = chat(theme_name);
        chat.start_typing(&mut host);
        click(&mut host, &chat, MODE_BUTTON_ID);
        assert_eq!(requests(&mut host, &mut chat, 0.0), [], "{theme_name}");
        chat.show_lines(&mut host, [].iter(), 0, 0.0);
        assert!(chat.has_keyboard(&host), "{theme_name}");
        assert_eq!((chat.typed_text(&host), host.desktop.view(chat.handle).unwrap().text(MODE_NAME_ID)), ("#", Some("CHAT_PARTY")), "{theme_name}");
        assert_eq!(type_and_send(&mut host, &mut chat, "gelin", 0.0), [say(ChatMode::Party, "gelin")], "{theme_name}");
        // The mode stays for the next line; its mark alone says nothing.
        assert_eq!(chat.typed_text(&host), "#", "{theme_name}");
        assert_eq!(type_and_send(&mut host, &mut chat, "", 0.0), [], "{theme_name}");
        assert!(!chat.is_typing(), "{theme_name}");
    }
}

#[test]
fn a_shout_has_to_wait_for_the_one_before() {
    let (mut host, mut chat) = chat("modern");
    chat.start_typing(&mut host);
    assert_eq!(type_and_send(&mut host, &mut chat, "!bir", 100.0), [say(ChatMode::Shout, "bir")]);
    assert_eq!(type_and_send(&mut host, &mut chat, "!iki", 114.9), [ChatRequest::RefuseShout]);
    assert_eq!(type_and_send(&mut host, &mut chat, "!üç", 115.0), [say(ChatMode::Shout, "üç")]);
}

#[test]
fn dragging_the_grip_up_makes_the_list_taller_and_it_stays_at_its_newest_line() {
    for theme_name in THEME_NAMES {
        let (mut host, mut chat) = chat(theme_name);
        let (few, many) = (lines(30), lines(31));
        chat.start_typing(&mut host);
        chat.show_lines(&mut host, few.iter(), 1, 10.0);
        let height = |host: &InterfaceHost, chat: &ChatScreen| {
            let view = host.desktop.view(chat.handle).unwrap();
            view.rectangle(view.structure().find(LINES_LIST_ID).unwrap()).height
        };
        assert!(drawn_texts(&mut host, &chat).contains(&"satır 29".to_owned()), "{theme_name}");
        assert_eq!(height(&host, &chat), STARTING_LINES_HEIGHT, "{theme_name}");
        let [x, y] = center_of(&host, &chat, GRIP_ID);
        // Beside the ornaments in the middle.
        host.desktop.pointer_moved(Some([x + 100.0, y]));
        host.desktop.pointer_button_changed(PointerButton::Primary, true);
        host.desktop.pointer_moved(Some([x + 100.0, y - 60.0]));
        host.desktop.pointer_button_changed(PointerButton::Primary, false);
        assert_eq!(requests(&mut host, &mut chat, 10.0), [], "{theme_name}");
        chat.show_lines(&mut host, many.iter(), 2, 10.0);
        assert!(drawn_texts(&mut host, &chat).contains(&"satır 30".to_owned()), "{theme_name}");
        assert_eq!(height(&host, &chat), STARTING_LINES_HEIGHT + 60.0, "{theme_name}");
    }
}

#[test]
fn another_theme_shows_the_same_half_typed_line() {
    let (mut host, mut chat) = chat("classic");
    chat.start_typing(&mut host);
    host.desktop.text_typed("yarım");
    chat.show_lines(&mut host, lines(2).iter(), 1, 10.0);
    // A theme without the screen borrows it.
    for theme_name in ["modern", "obsidian"] {
        host.set_theme_directory(ThemeLibrary::discover().unwrap().theme_directory(theme_name)).unwrap();
        chat.refresh(&mut host);
        chat.show_lines(&mut host, lines(2).iter(), 1, 10.0);
        assert!(chat.has_keyboard(&host), "{theme_name}");
        let drawn = drawn_texts(&mut host, &chat);
        assert!(drawn.contains(&"yarım".to_owned()) && drawn.contains(&"satır 1".to_owned()), "{theme_name}: {drawn:?}");
    }
}

#[test]
fn leaving_the_place_closes_the_window_and_forgets_the_sent_lines() {
    let (mut host, mut chat) = chat("classic");
    chat.start_typing(&mut host);
    type_and_send(&mut host, &mut chat, "eski", 0.0);
    chat.leave_place(&mut host);
    assert!(!chat.is_typing());
    chat.start_typing(&mut host);
    chat.show_older_line(&mut host);
    assert_eq!(chat.typed_text(&host), "");
}

#[test]
fn the_input_takes_no_more_than_the_old_client_let_a_player_type() {
    let (mut host, mut chat) = chat("modern");
    chat.start_typing(&mut host);
    host.desktop.text_typed(&"ş".repeat(200));
    assert_eq!(chat.typed_text(&host).chars().count(), 76);
}

#[test]
fn a_whisper_leaves_the_chat_and_the_button_asks_for_a_name() {
    for theme_name in THEME_NAMES {
        let (mut host, mut chat) = chat(theme_name);
        chat.start_typing(&mut host);
        assert_eq!(type_and_send(&mut host, &mut chat, "/w Cabbar selam", 10.0), [ChatRequest::Whisper { name: "Cabbar".to_owned(), text: Some("selam".to_owned()) }], "{theme_name}");
        assert!(chat.is_typing(), "{theme_name}: the player may go on in the chat");
        assert_eq!(chat.typed_text(&host), "");
        assert_eq!(type_and_send(&mut host, &mut chat, "/w Cabbar", 10.0), [ChatRequest::Whisper { name: "Cabbar".to_owned(), text: None }], "{theme_name}");
        assert!(!chat.is_typing(), "{theme_name}: the whisper window takes the keyboard");
        chat.start_typing(&mut host);
        click(&mut host, &chat, WHISPER_BUTTON_ID);
        assert_eq!(requests(&mut host, &mut chat, 10.0), [ChatRequest::Whisper { name: String::new(), text: None }], "{theme_name}");
    }
}
