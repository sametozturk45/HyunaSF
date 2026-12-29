//! Unit tests of `src/game/src/whisper.rs`; compiled into that module as its `tests` child.

use super::*;

fn message(text: &[u8], has_links: bool) -> WhisperText {
    WhisperText::Message { text: text.to_vec(), has_links }
}

#[test]
fn the_tenth_whisper_within_five_seconds_is_one_too_many() {
    let mut guard = FloodGuard::default();
    assert!((0..9).all(|step| !guard.is_flooding(1_000 + step)));
    assert!(guard.is_flooding(5_999));
}

#[test]
fn whispers_are_counted_anew_after_five_seconds() {
    let mut guard = FloodGuard::default();
    assert!((0..9).all(|_| !guard.is_flooding(1_000)));
    assert!((0..9).all(|_| !guard.is_flooding(6_000)));
}

#[test]
fn a_whisper_arrives_unless_nobody_is_there_or_one_side_refuses_whispers() {
    let (open, closed) = (BlockMode::EXCHANGE, BlockMode::WHISPER);
    assert_eq!(check_delivery(open, Some(open)), Ok(()));
    assert_eq!(check_delivery(open, None), Err(WhisperRefusal::NotInGame));
    assert_eq!(check_delivery(open, Some(closed)), Err(WhisperRefusal::TargetBlocks));
    // The own refusal comes first, whether the other one is there or not.
    assert_eq!(check_delivery(closed, None), Err(WhisperRefusal::SenderBlocks));
    assert_eq!(check_delivery(closed, Some(closed)), Err(WhisperRefusal::SenderBlocks));
}

#[test]
fn the_text_ends_at_its_terminator_and_keeps_its_bytes() {
    // 0xFE is a Turkish letter in windows-1254.
    assert_eq!(prepare_text(b"ho\xFE geldin\0rest", &[]), message(b"ho\xFE geldin", false));
    assert_eq!(prepare_text(b"\0rest", &[]), WhisperText::Empty);
}

#[test]
fn a_text_is_cut_to_the_longest_chat_line() {
    assert_eq!(prepare_text(&[b'a'; 600], &[]), message(&[b'a'; 512], false));
}

#[test]
fn banned_words_become_stars() {
    let words = ["bad".to_string(), "worse".to_string()];
    assert_eq!(prepare_text(b"badbad and worse, Bad", &words), message(b"****** and *****, Bad", false));
}

#[test]
fn an_item_link_names_its_item_by_number() {
    let text = b"look |cffffffff|Hitem:1b:0:0|h[Sword]|h|r and |Hitem:A:0|h[Axe]|h|r";
    assert_eq!(prepare_text(text, &[]), message(b"look |cffffffff|Hitem:1b:0:0|h[[IN;27]]|h|r and |Hitem:A:0|h[[IN;10]]|h|r", true));
}

#[test]
fn a_broken_link_stays_as_it_is() {
    for text in [&b"|Hitem:"[..], b"|Hitem:1b:0", b"|Hitem:1b:0|h[Sword", b"|Hitem:zz:0|h[Sword]|h|r"] {
        assert_eq!(prepare_text(text, &[]), message(text, true));
    }
}

#[test]
fn colors_need_a_link_and_a_written_bar_is_no_color() {
    assert_eq!(prepare_text(b"|cffff0000red|r", &[]), WhisperText::ColorsWithoutLink);
    assert_eq!(prepare_text(b"||cffff0000", &[]), message(b"||cffff0000", false));
}

#[test]
fn the_packets_say_who_and_why() {
    let name = PlayerName::from_text("Hyuna");
    let bytes = message_packet(name, 2, true, b"hi", true);
    let head = Whisper::decode(&mut &bytes[..]).unwrap();
    assert_eq!((head.header, usize::from(head.size), u32::from(head.kind), head.empire, head.can_format), (game_to_client::WHISPER, bytes.len(), WHISPER_TYPE_GM, 2, true));
    assert_eq!((head.name_from.to_text_lossy(), &bytes[34..]), ("Hyuna".to_string(), &b"hi"[..]));
    let kind_of = |bytes: Vec<u8>| u32::from(Whisper::decode(&mut &bytes[..]).unwrap().kind);
    assert_eq!(kind_of(message_packet(name, 2, false, b"hi", false)), WHISPER_TYPE_NORMAL);
    assert_eq!(kind_of(refusal_packet(WhisperRefusal::NotInGame, name)), WHISPER_TYPE_NOT_EXIST);
    assert_eq!(kind_of(refusal_packet(WhisperRefusal::TargetBlocks, name)), WHISPER_TYPE_TARGET_BLOCKED);
    assert_eq!(kind_of(refusal_packet(WhisperRefusal::SenderBlocks, name)), WHISPER_TYPE_SENDER_BLOCKED);
    assert_eq!(&colors_refused_packet(name, b"Prism")[34..], b"[LS;1027;Prism]\0");
}
