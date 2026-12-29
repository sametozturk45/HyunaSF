//! Whispers between two players on the same core, and refusing them (`/setblockmode`).

#[path = "../common/mod.rs"]
mod common;
use common::*;

use hyunasf_client::events::ServerEvent;
use hyunasf_game_service::affects::AFFECT_BLOCK_CHAT;
use hyunasf_game_service::block_mode::BlockMode;
use hyunasf_game_service::skill_casting::SkillEffect;
use hyunasf_game_service::world::PlayerEvent;
use hyunasf_protocol::generated::client_to_game::Whisper as ClientWhisper;
use hyunasf_protocol::generated::constants::{WHISPER_TYPE_GM, WHISPER_TYPE_NORMAL, WHISPER_TYPE_NOT_EXIST, WHISPER_TYPE_SENDER_BLOCKED, WHISPER_TYPE_TARGET_BLOCKED};
use hyunasf_protocol::generated::game_to_client::Whisper;

fn whisper_to(name: &str, text: &[u8]) -> Vec<u8> {
    let size = (<ClientWhisper as WireCodec>::WIRE_SIZE + text.len() + 1) as u16;
    let mut packet = ClientWhisper { header: client_to_game::WHISPER, size, name_to: FixedCString::from_text(name) }.to_wire_bytes();
    packet.extend_from_slice(text);
    packet.push(0);
    packet
}

/// Reads one whisper: its kind, the name in it and the text.
async fn read_whisper(client: &mut TestClient) -> (u32, String, Vec<u8>) {
    let fixed = <Whisper as WireCodec>::WIRE_SIZE;
    let head = Whisper::decode(&mut &client.read(fixed).await[..]).unwrap();
    assert_eq!(head.header, game_to_client::WHISPER);
    let text = client.read(usize::from(head.size) - fixed).await;
    (u32::from(head.kind), head.name_from.to_text_lossy(), text)
}

/// `hero` and `neighbour`, both in the game.
async fn hero_and_neighbour() -> (TestClient, TestClient, Arc<ServiceContext>) {
    let (mut hero, _task, _requests, context) = connect_full(ServiceRole::GameChannelCore, None).await;
    enter_game(&mut hero).await;
    let (mut neighbour, _second_task) = attach_client(&context);
    enter_game_as(&mut neighbour, NEIGHBOUR_NAME).await;
    read_appearance(&mut hero).await;
    read_appearance(&mut neighbour).await;
    (hero, neighbour, context)
}

async fn refuse(client: &mut TestClient, bits: u8) {
    client.send(&chat_request(chat::CHAT_TYPE_TALKING, &format!("/setblockmode {bits}"))).await;
    assert_eq!(read_chat(client).await, (chat::CHAT_TYPE_COMMAND, 0, format!("setblockmode {bits}")));
}

#[tokio::test]
async fn a_whisper_reaches_the_player_of_that_name_and_can_be_answered() {
    let (mut hero, mut neighbour, _context) = hero_and_neighbour().await;
    hero.send(&whisper_to("NEIGHBOUR", b"ho\xFE geldin")).await;
    assert_eq!(read_whisper(&mut neighbour).await, (WHISPER_TYPE_NORMAL, "hero".to_string(), b"ho\xFE geldin".to_vec()));
    neighbour.send(&whisper_to("hero", b"thanks")).await;
    // The first thing the hero reads: its own whisper did not come back to it.
    assert_eq!(read_whisper(&mut hero).await, (WHISPER_TYPE_NORMAL, NEIGHBOUR_NAME.to_string(), b"thanks".to_vec()));
}

#[tokio::test]
async fn a_whisper_to_nobody_is_answered_and_one_to_oneself_is_not() {
    let (mut hero, _task, _requests, _context) = connect_full(ServiceRole::GameChannelCore, None).await;
    enter_game(&mut hero).await;
    hero.send(&whisper_to("hero", b"me")).await;
    hero.send(&whisper_to("stranger", b"hello")).await;
    assert_eq!(read_whisper(&mut hero).await, (WHISPER_TYPE_NOT_EXIST, "stranger".to_string(), Vec::new()));
}

#[tokio::test]
async fn whispers_can_be_refused_and_allowed_again() {
    let (mut hero, mut neighbour, _context) = hero_and_neighbour().await;
    refuse(&mut neighbour, 8).await;
    hero.send(&whisper_to(NEIGHBOUR_NAME, b"hello")).await;
    assert_eq!(read_whisper(&mut hero).await, (WHISPER_TYPE_TARGET_BLOCKED, NEIGHBOUR_NAME.to_string(), Vec::new()));
    // Who refuses whispers sends none either.
    neighbour.send(&whisper_to("hero", b"hello")).await;
    assert_eq!(read_whisper(&mut neighbour).await, (WHISPER_TYPE_SENDER_BLOCKED, "hero".to_string(), Vec::new()));
    refuse(&mut neighbour, 0).await;
    hero.send(&whisper_to(NEIGHBOUR_NAME, b"again")).await;
    assert_eq!(read_whisper(&mut neighbour).await, (WHISPER_TYPE_NORMAL, "hero".to_string(), b"again".to_vec()));
}

#[tokio::test]
async fn the_whisper_of_a_game_master_is_marked() {
    let (mut hero, _task, _requests, context) = connect_full(ServiceRole::GameChannelCore, None).await;
    publish_game_master(&context, 5);
    let (mut neighbour, _second_task) = attach_client(&context);
    enter_game_as(&mut neighbour, NEIGHBOUR_NAME).await;
    enter_game(&mut hero).await;
    read_appearance(&mut neighbour).await;
    hero.send(&whisper_to(NEIGHBOUR_NAME, b"hello")).await;
    assert_eq!(read_whisper(&mut neighbour).await, (WHISPER_TYPE_GM, "hero".to_string(), b"hello".to_vec()));
}

#[tokio::test]
async fn a_flood_of_whispers_closes_the_connection() {
    let (mut hero, task, _requests, _context) = connect_full(ServiceRole::GameChannelCore, None).await;
    enter_game(&mut hero).await;
    // Each answer comes back from the db service first; the tenth whisper gets none.
    for _ in 0..9 {
        hero.send(&whisper_to("stranger", b"hello")).await;
        assert_eq!(read_whisper(&mut hero).await.0, WHISPER_TYPE_NOT_EXIST);
    }
    hero.send(&whisper_to("stranger", b"hello")).await;
    let phase = Phase::decode(&mut &hero.read(2).await[..]).unwrap();
    assert_eq!(u32::from(phase.phase), PHASE_CLOSE);
    assert!(task.await.unwrap().is_ok());
}

/// Reads until the client gets this chat line.
async fn wait_for_line(connection: &mut hyunasf_client::transport::ServerConnection<DuplexStream>, wanted: &str) {
    wait_for_event(connection, |event| match event {
        ServerEvent::Chat(line) if line.text == wanted => Some(()),
        _ => None,
    })
    .await;
}

#[tokio::test]
async fn refusing_whispers_lasts_over_a_logout() {
    let (client, _task, _requests, context) = connect_full(ServiceRole::GameChannelCore, None).await;
    drop(client);
    let (mut hero, _) = enter_game_as_core(&context).await;
    hero.send(&chat_request(chat::CHAT_TYPE_TALKING, "/setblockmode 8")).await.unwrap();
    wait_for_line(&mut hero, "setblockmode 8").await;
    drop(hero);
    while context.world.player_count() > 0 {
        tokio::task::yield_now().await;
    }
    let (mut hero, _) = enter_game_as_core(&context).await;
    wait_for_line(&mut hero, "setblockmode 8").await;
    assert_eq!(context.world.addressed_player("hero", 0).map(|hero| hero.block_mode), Some(BlockMode::WHISPER));
}

#[tokio::test]
async fn who_may_not_talk_may_not_whisper() {
    let (client, _task, _requests, context) = connect_full(ServiceRole::GameChannelCore, None).await;
    drop(client);
    let (mut hero, played) = enter_game_as_core(&context).await;
    let ban = SkillEffect::Timed { apply_on: 0, amount: 0, flag: 0, duration_seconds: 300, sp_cost: 0, replaces: true };
    context.world.notify(played.vid, PlayerEvent::SkillEffects { skill_vnum: AFFECT_BLOCK_CHAT, effects: vec![ban] });
    wait_for_event(&mut hero, |event| matches!(event, ServerEvent::AffectAdded { kind: AFFECT_BLOCK_CHAT, .. }).then_some(())).await;
    hero.send(&whisper_to("stranger", b"hello")).await.unwrap();
    wait_for_line(&mut hero, "[LS;652]").await;
}

/// A whisper of `stranger` on another core, as the db service brings it.
fn from_another_core(target: &str, text: &[u8]) -> DbFrame {
    let packet = hyunasf_game_service::whisper::message_packet(FixedCString::from_text("stranger"), 1, false, text, false);
    let whisper = RelayedWhisper { target_name: Packed(FixedCString::from_text(target)), packet };
    let delivery = RelayDelivery::Whisper { sender: ReturnAddress { core: 4, handle: 77 }, whisper };
    DbFrame { header: DB_TO_GAME_RELAY, handle: 0, payload: Bytes::from(delivery.to_message_bytes()) }
}

/// The next message for another core among what the db service gets.
async fn next_relayed(frames: &mut tokio::sync::mpsc::UnboundedReceiver<DbFrame>) -> RelayRequest {
    loop {
        let frame = frames.recv().await.expect("the db service is gone");
        if frame.header == GAME_TO_DB_RELAY {
            return RelayRequest::from_message_bytes(&frame.payload).unwrap();
        }
    }
}

#[tokio::test]
async fn a_whisper_from_another_core_arrives_or_tells_its_sender_why_not() {
    let (mut hero, context, mut frames) = connect_watching_the_db().await;
    enter_game(&mut hero).await;
    hyunasf_game_service::core_relay::receive(&context, &from_another_core("Hero", b"hello"));
    assert_eq!(read_whisper(&mut hero).await, (WHISPER_TYPE_NORMAL, "stranger".to_string(), b"hello".to_vec()));
    refuse(&mut hero, 8).await;
    for (target, expected) in [("hero", WhisperRefusal::TargetBlocks), ("nobody", WhisperRefusal::NotInGame)] {
        hyunasf_game_service::core_relay::receive(&context, &from_another_core(target, b"hello"));
        let target_name = Packed(FixedCString::from_text(target));
        assert_eq!(next_relayed(&mut frames).await, RelayRequest::WhisperRefused { sender: ReturnAddress { core: 4, handle: 77 }, target_name, refusal: expected });
    }
}

#[tokio::test]
async fn a_whisper_to_somebody_who_is_not_here_goes_to_the_other_cores() {
    let (mut hero, _context, mut frames) = connect_watching_the_db().await;
    enter_game(&mut hero).await;
    hero.send(&whisper_to("stranger", b"hello")).await;
    let RelayRequest::Whisper { whisper: RelayedWhisper { target_name: Packed(target_name), packet } } = next_relayed(&mut frames).await else { panic!("no whisper") };
    let head = Whisper::decode(&mut &packet[..]).unwrap();
    assert_eq!((target_name.to_text_lossy().as_str(), head.name_from.to_text_lossy().as_str(), &packet[34..]), ("stranger", "hero", &b"hello"[..]));
    // Who refuses whispers sends none to other cores either.
    assert_eq!(read_whisper(&mut hero).await.0, WHISPER_TYPE_NOT_EXIST);
    refuse(&mut hero, 8).await;
    hero.send(&whisper_to("stranger", b"hello")).await;
    assert_eq!(read_whisper(&mut hero).await.0, WHISPER_TYPE_SENDER_BLOCKED);
    while let Ok(frame) = frames.try_recv() {
        assert_ne!(frame.header, GAME_TO_DB_RELAY);
    }
}
