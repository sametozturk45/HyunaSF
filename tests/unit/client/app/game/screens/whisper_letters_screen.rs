//! Unit tests of `src/client/app/src/game/screens/whisper_letters_screen.rs`; compiled into that module as its `tests` child.
//! What the letters do together with the windows is tested in `whisper_windows.rs`.

use hyunasf_assets::formats::interface_texts::InterfaceTexts;

use super::*;
use crate::game::whispers::{Voice, WhisperLine, Whispers};
use crate::interface_theme::ThemeLibrary;

#[test]
fn there_is_nothing_to_see_without_letters_and_a_read_one_does_not_blink() {
    let mut host = InterfaceHost::new(ThemeLibrary::discover().unwrap().theme_directory("modern"), InterfaceTexts::default());
    let mut letters = WhisperLettersScreen::open(&mut host).unwrap();
    assert!(!host.desktop.is_shown(letters.handle));

    let mut whispers = Whispers::default();
    whispers.receive("Cabbar", WhisperLine::said(Voice::Player, "Cabbar", "selam"));
    whispers.open("Cabbar");
    whispers.minimize("Cabbar");
    letters.show_letters(&mut host, whispers.letters());
    assert!(host.desktop.is_shown(letters.handle));
    letters.update(&mut host, BLINK_SECONDS * 1.5);
    assert!(!letters.is_blinked_out, "its lines were read");
}
