//! Whispers between two Rust client cores: what one sends is what the other reads, and the stream goes on behind it.

#[path = "../common/mod.rs"]
mod common;
use common::*;
use hyunasf_client::events::ServerEvent;
use hyunasf_client::whisper::{WhisperKind, WhisperNotice};

async fn next_whisper(client: &mut hyunasf_client::transport::ServerConnection<tokio::io::DuplexStream>) -> WhisperNotice {
    wait_for_event(client, |event| if let ServerEvent::Whispered(notice) = event { Some(notice) } else { None }).await
}

#[tokio::test]
async fn a_whisper_and_its_answer_arrive_whole() {
    let (_socket, _task, _requests, context) = connect_full(ServiceRole::GameChannelCore, None).await;
    let (mut hero, hero_character) = enter_game_as_core(&context).await;
    let (mut neighbour, _) = enter_game_as_core_with(&context, NEIGHBOUR_NAME).await;

    // "hoş geldin" in the code page of the server's texts, twice: the second is only read when the first was cut right.
    for _ in 0..2 {
        hero.send_whisper(NEIGHBOUR_NAME, b"ho\xFE geldin").await.unwrap();
    }
    let expected = WhisperNotice { kind: WhisperKind::Message, partner_name: "hero".to_owned(), text: b"ho\xFE geldin".to_vec(), has_marks: false };
    assert_eq!(next_whisper(&mut neighbour).await, expected);
    assert_eq!(next_whisper(&mut neighbour).await, expected);

    neighbour.send_whisper("hero", b"thanks").await.unwrap();
    // The first whisper the hero hears of is the answer: its own ones do not come back.
    let answer = next_whisper(&mut hero).await;
    assert_eq!((answer.partner_name.as_str(), answer.text.as_slice()), (NEIGHBOUR_NAME, &b"thanks"[..]));
    // Any other packet is still read behind it.
    hero.send_chat(chat::CHAT_TYPE_TALKING, "hello").await.unwrap();
    let heard = wait_for_event(&mut neighbour, |event| if let ServerEvent::Chat(message) = event { Some(message) } else { None }).await;
    assert_eq!((heard.speaker_vid, heard.text.as_str()), (hero_character.vid, "hero : hello"));
}

#[tokio::test]
async fn a_whisper_that_does_not_arrive_is_answered_with_the_reason() {
    let (_socket, _task, _requests, context) = connect_full(ServiceRole::GameChannelCore, None).await;
    let (mut hero, _) = enter_game_as_core(&context).await;
    let (mut neighbour, _) = enter_game_as_core_with(&context, NEIGHBOUR_NAME).await;

    hero.send_whisper("stranger", b"hello").await.unwrap();
    let notice = next_whisper(&mut hero).await;
    assert_eq!((notice.kind, notice.partner_name.as_str(), notice.text.len()), (WhisperKind::NotInGame, "stranger", 0));

    neighbour.send_chat(chat::CHAT_TYPE_TALKING, "/setblockmode 8").await.unwrap();
    wait_for_event(&mut neighbour, |event| if let ServerEvent::Chat(message) = event { (message.text == "setblockmode 8").then_some(()) } else { None }).await;
    hero.send_whisper(NEIGHBOUR_NAME, b"hello").await.unwrap();
    assert_eq!(next_whisper(&mut hero).await.kind, WhisperKind::RefusedByPartner);
    neighbour.send_whisper("hero", b"hello").await.unwrap();
    assert_eq!(next_whisper(&mut neighbour).await.kind, WhisperKind::RefusedByOneself);
}
