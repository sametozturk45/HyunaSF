//! Unit tests of `src/game/src/chat.rs`; compiled into that module as its `tests` child.

use super::*;

#[test]
fn commands_and_speech_are_told_apart() {
    assert_eq!(interpret_chat_text(b"/logout\0"), ChatInput::Exit(ExitCommand::Logout));
    assert_eq!(interpret_chat_text(b"/quit\0"), ChatInput::Exit(ExitCommand::Quit));
    assert_eq!(interpret_chat_text(b"/phase_select\0"), ChatInput::Exit(ExitCommand::PhaseSelect));
    assert_eq!(interpret_chat_text(b"/dance now\0"), ChatInput::UnknownCommand("dance now".into()));
    assert_eq!(interpret_chat_text(b"hello there\0"), ChatInput::Speech(b"hello there".to_vec()));
    // A lone slash is just text, and a missing terminator is tolerated.
    assert_eq!(interpret_chat_text(b"/\0"), ChatInput::Speech(b"/".to_vec()));
    assert_eq!(interpret_chat_text(b"hi"), ChatInput::Speech(b"hi".to_vec()));
}

#[test]
fn a_chat_packet_announces_its_total_size() {
    let packet = chat_packet(CHAT_TYPE_TALKING, 7, 2, "Hero : hi");
    let fixed = <Chat as WireCodec>::WIRE_SIZE;
    assert_eq!(packet.len(), fixed + 9);
    assert_eq!(packet[0], game_to_client::CHAT);
    assert_eq!(u16::from_le_bytes([packet[1], packet[2]]) as usize, packet.len());
    assert_eq!(&packet[fixed..], b"Hero : hi");
    assert_eq!(speech_line(b"Hero", b"hi"), b"Hero : hi");
}

#[test]
fn the_countdown_announces_three_two_one_and_then_fires() {
    let mut countdown = ExitCountdown::start(ExitCommand::Quit);
    assert_eq!(countdown.tick(), CountdownStep::Remaining(3));
    assert_eq!(countdown.tick(), CountdownStep::Remaining(2));
    assert_eq!(countdown.tick(), CountdownStep::Remaining(1));
    assert_eq!(countdown.tick(), CountdownStep::Finished);
    assert_eq!(remaining_seconds_line(3), "[LS;510;3]");
}

#[test]
fn turkish_letters_of_the_old_client_are_passed_on_untouched() {
    // "şeker" in windows-1254: 0xFE is "ş", not valid UTF-8.
    let said = b"\xfeeker\0";
    assert_eq!(interpret_chat_text(said), ChatInput::Speech(b"\xfeeker".to_vec()));
    let packet = chat_packet_bytes(CHAT_TYPE_TALKING, 7, 1, &speech_line(b"Ay\xfee", b"\xfeeker"));
    assert!(packet.ends_with(b"Ay\xfee : \xfeeker"));
}
