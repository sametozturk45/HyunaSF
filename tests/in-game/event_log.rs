//! What a core reports about its characters: the events for the log database and who is in the game.

#[path = "../common/mod.rs"]
mod common;
use common::*;

use hyunasf_protocol::game_events::headers::{GAME_TO_DB_LOG, GAME_TO_DB_PRESENCE};
use hyunasf_protocol::game_events::{ChatRecordKind, EventCounterpart, EventItem, GameEvent, GameEventKind, LogRecord, PresenceChange};
use hyunasf_protocol::message_codec::MessageCodec;
use tokio::sync::mpsc::UnboundedReceiver;

const PATIENCE: std::time::Duration = std::time::Duration::from_secs(10);

async fn next_with_header(frames: &mut UnboundedReceiver<DbFrame>, header: u8) -> DbFrame {
    let found = async {
        loop {
            let frame = frames.recv().await.expect("the connection is gone");
            if frame.header == header {
                return frame;
            }
        }
    };
    tokio::time::timeout(PATIENCE, found).await.expect("no such report came")
}

/// The next report, which has a single record.
async fn next_record(frames: &mut UnboundedReceiver<DbFrame>) -> LogRecord {
    let mut records = Vec::<LogRecord>::from_message_bytes(&next_with_header(frames, GAME_TO_DB_LOG).await.payload).unwrap();
    assert_eq!(records.len(), 1, "{records:?}");
    records.remove(0)
}

async fn next_event(frames: &mut UnboundedReceiver<DbFrame>) -> GameEvent {
    match next_record(frames).await {
        LogRecord::Event { event } => event,
        LogRecord::Chat { chat } => panic!("an event was expected, not {chat:?}"),
    }
}

#[tokio::test]
async fn a_login_a_spoken_line_and_a_logout_are_reported() {
    let (mut client, _context, mut frames) = connect_watching_the_db().await;
    enter_game(&mut client).await;
    let login = next_event(&mut frames).await;
    assert_eq!((login.kind, login.subject.account_id, login.subject.character_id, login.subject.character_name.as_str()), (GameEventKind::Login, 5, 900, "hero"));
    assert_eq!((login.subject.ip_address.as_str(), login.subject.map_index, login.subject.x, login.subject.y), ("192.0.2.7", 1, 1_000, 1_000));

    client.send(&chat_request(chat::CHAT_TYPE_TALKING, "hello there")).await;
    let LogRecord::Chat { chat: said } = next_record(&mut frames).await else { panic!("a chat record was expected") };
    assert_eq!((said.kind, said.message.as_str(), said.subject.character_id), (ChatRecordKind::Talk, "hello there", 900));

    drop(client);
    let logout = next_event(&mut frames).await;
    assert_eq!(logout.kind, GameEventKind::Logout);
    assert!(logout.detail.unwrap().ends_with(" s"));
}

#[tokio::test]
async fn the_db_service_knows_who_is_in_the_game_until_everything_was_stored() {
    let (mut client, _context, mut frames) = connect_watching_the_db().await;
    enter_game(&mut client).await;
    let presence = PresenceChange::from_message_bytes(&next_with_header(&mut frames, GAME_TO_DB_PRESENCE).await.payload).unwrap();
    let PresenceChange::InGame { character } = presence else { panic!("{presence:?}") };
    assert_eq!((character.player_id, character.account_id, character.account_name.as_str(), character.map_index), (900, 5, "hero", 1));
    drop(client);
    let mut is_stored = false;
    loop {
        let frame = tokio::time::timeout(PATIENCE, frames.recv()).await.unwrap().unwrap();
        is_stored |= frame.header == game_to_db::PLAYER_SAVE;
        if frame.header == GAME_TO_DB_PRESENCE {
            assert_eq!(PresenceChange::from_message_bytes(&frame.payload).unwrap(), PresenceChange::Left { player_id: 900 });
            break;
        }
    }
    assert!(is_stored, "the character is stored before it is reported as gone");
}

#[tokio::test]
async fn a_game_master_command_is_reported_and_a_refused_one_is_not() {
    let (mut client, context, mut frames) = connect_watching_the_db().await;
    publish_game_master(&context, 5);
    enter_game(&mut client).await;
    assert_eq!(next_event(&mut frames).await.kind, GameEventKind::Login);
    client.send(&chat_request(chat::CHAT_TYPE_TALKING, "/no_such_command")).await;
    client.send(&chat_request(chat::CHAT_TYPE_TALKING, "/item 27001 25")).await;
    let event = next_event(&mut frames).await;
    assert_eq!((event.kind, event.detail.as_deref()), (GameEventKind::GmCommand, Some("/item 27001 25")));
    assert_eq!(event.item, Some(EventItem { id: Some(5000), vnum: 27001, count: 25 }));
}

#[tokio::test]
async fn a_command_aimed_at_another_character_names_it() {
    let (mut client, context, mut frames) = connect_watching_the_db().await;
    publish_game_master(&context, 5);
    enter_game(&mut client).await;
    let (mut other, _task) = attach_client(&context);
    enter_game(&mut other).await;
    client.send(&chat_request(chat::CHAT_TYPE_TALKING, "/warp HERO")).await;
    let command = loop {
        let event = next_event(&mut frames).await;
        if event.kind == GameEventKind::GmCommand {
            break event;
        }
    };
    assert_eq!(command.counterpart, Some(EventCounterpart { character_id: 900, name: "hero".into() }));
}

#[tokio::test]
async fn a_player_without_the_rank_leaves_no_command_behind() {
    let (mut client, context, mut frames) = connect_watching_the_db().await;
    publish_game_master(&context, 0);
    enter_game(&mut client).await;
    assert_eq!(next_event(&mut frames).await.kind, GameEventKind::Login);
    client.send(&chat_request(chat::CHAT_TYPE_TALKING, "/item 27001 25")).await;
    client.send(&chat_request(chat::CHAT_TYPE_TALKING, "well")).await;
    assert!(matches!(next_record(&mut frames).await, LogRecord::Chat { chat } if chat.message == "well"));
}
