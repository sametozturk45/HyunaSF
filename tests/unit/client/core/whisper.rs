//! Unit tests of `src/client/core/src/whisper.rs`; compiled into that module as its `tests` child.

use hyunasf_protocol::generated::constants::{WHISPER_TYPE_ERROR, WHISPER_TYPE_SYSTEM};
use hyunasf_protocol::generated::headers::game_to_client as header;
use hyunasf_protocol::wire::FixedCString;

use super::*;

fn whisper_packet(kind: u32, name: &str, text: &[u8], can_format: bool) -> Vec<u8> {
    let size = (Whisper::WIRE_SIZE + text.len()) as u16;
    let mut packet = Whisper { header: header::WHISPER, size, kind: kind as u8, name_from: FixedCString::from_text(name), can_format, empire: 1, country: Default::default() }.to_wire_bytes();
    packet.extend_from_slice(text);
    packet
}

#[test]
fn a_whisper_carries_its_speaker_and_the_bytes_of_its_text() {
    let notice = WhisperNotice::decode(&whisper_packet(WHISPER_TYPE_NORMAL, "Cabbar", b"ho\xFE geldin", false)).unwrap();
    assert_eq!(notice, WhisperNotice { kind: WhisperKind::Message, partner_name: "Cabbar".to_owned(), text: b"ho\xFE geldin".to_vec(), has_marks: false });
}

#[test]
fn every_number_says_what_the_notice_is_about() {
    let kind_of = |number| WhisperNotice::decode(&whisper_packet(number, "Cabbar", b"", true)).unwrap().kind;
    assert_eq!(kind_of(WHISPER_TYPE_GM), WhisperKind::GameMasterMessage);
    assert_eq!(kind_of(WHISPER_TYPE_NOT_EXIST), WhisperKind::NotInGame);
    assert_eq!(kind_of(WHISPER_TYPE_TARGET_BLOCKED), WhisperKind::RefusedByPartner);
    assert_eq!(kind_of(WHISPER_TYPE_SENDER_BLOCKED), WhisperKind::RefusedByOneself);
    for number in [WHISPER_TYPE_ERROR, WHISPER_TYPE_SYSTEM, 77] {
        assert_eq!(kind_of(number), WhisperKind::SystemMessage, "{number}");
    }
}

#[test]
fn the_nul_byte_behind_a_refusal_text_is_not_part_of_it() {
    let notice = WhisperNotice::decode(&whisper_packet(WHISPER_TYPE_ERROR, "Cabbar", b"[LS;1027;Prizma]\0", true)).unwrap();
    assert_eq!((notice.text.as_slice(), notice.has_marks), (&b"[LS;1027;Prizma]"[..], true));
}

#[test]
fn a_packet_that_is_shorter_than_it_says_does_not_panic() {
    let packet = whisper_packet(WHISPER_TYPE_NORMAL, "Cabbar", b"hello", false);
    assert_eq!(WhisperNotice::decode(&packet[..packet.len() - 2]).unwrap().text, b"hel");
    assert!(WhisperNotice::decode(&packet[..Whisper::WIRE_SIZE - 1]).is_err());
    let mut too_short_size = packet;
    too_short_size[1..3].copy_from_slice(&3u16.to_le_bytes());
    assert_eq!(WhisperNotice::decode(&too_short_size).unwrap().text, b"");
}
