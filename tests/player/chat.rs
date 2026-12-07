//! Chat and the exit commands (/logout, /quit, /phase_select).

#[path = "../common/mod.rs"]
mod common;
use common::*;

#[tokio::test]
async fn spoken_text_comes_back_with_the_name_of_the_speaker() {
    let (mut client, _task, _requests, _context) = connect_full(ServiceRole::GameChannelCore, None).await;
    let vid = enter_game(&mut client).await;
    client.send(&chat_request(chat::CHAT_TYPE_TALKING, "hello")).await;
    assert_eq!(read_chat(&mut client).await, (chat::CHAT_TYPE_TALKING, vid, "hero : hello".to_string()));
}

#[tokio::test(start_paused = true)]
async fn logout_counts_down_and_then_closes_the_connection() {
    let (mut client, task, _requests, _context) = connect_full(ServiceRole::GameChannelCore, None).await;
    enter_game(&mut client).await;
    client.send(&chat_request(chat::CHAT_TYPE_TALKING, "/logout")).await;
    for expected in ["[LS;512]", "[LS;510;3]", "[LS;510;2]", "[LS;510;1]"] {
        let (kind, _, text) = read_chat(&mut client).await;
        assert_eq!((kind, text.as_str()), (chat::CHAT_TYPE_INFO, expected));
    }
    let phase = Phase::decode(&mut &client.read(2).await[..]).unwrap();
    assert_eq!(u32::from(phase.phase), PHASE_CLOSE);
    assert!(task.await.unwrap().is_ok());
}

#[tokio::test(start_paused = true)]
async fn a_second_exit_command_cancels_the_first() {
    let (mut client, _task, _requests, _context) = connect_full(ServiceRole::GameChannelCore, None).await;
    enter_game(&mut client).await;
    client.send(&chat_request(chat::CHAT_TYPE_TALKING, "/quit")).await;
    assert_eq!(read_chat(&mut client).await.2, "[LS;513]");
    assert_eq!(read_chat(&mut client).await.2, "[LS;510;3]");
    client.send(&chat_request(chat::CHAT_TYPE_TALKING, "/quit")).await;
    assert_eq!(read_chat(&mut client).await.2, "[LS;511]");
    // Nothing follows: the connection stays in the game, so ordinary chat still works.
    client.send(&chat_request(chat::CHAT_TYPE_TALKING, "still here")).await;
    assert_eq!(read_chat(&mut client).await.2, "hero : still here");
}

#[tokio::test(start_paused = true)]
async fn quit_asks_the_client_to_close_itself() {
    let (mut client, task, _requests, _context) = connect_full(ServiceRole::GameChannelCore, None).await;
    enter_game(&mut client).await;
    client.send(&chat_request(chat::CHAT_TYPE_TALKING, "/quit")).await;
    for _ in 0..4 {
        read_chat(&mut client).await;
    }
    assert_eq!(read_chat(&mut client).await, (chat::CHAT_TYPE_COMMAND, 0, "quit".to_string()));
    let phase = Phase::decode(&mut &client.read(2).await[..]).unwrap();
    assert_eq!(u32::from(phase.phase), PHASE_CLOSE);
    assert!(task.await.unwrap().is_ok());
}

#[tokio::test(start_paused = true)]
async fn phase_select_returns_to_the_selection_where_a_character_can_be_chosen_again() {
    let (mut client, _task, _requests, _context) = connect_full(ServiceRole::GameChannelCore, None).await;
    enter_game(&mut client).await;
    client.send(&chat_request(chat::CHAT_TYPE_TALKING, "/phase_select")).await;
    for _ in 0..4 {
        read_chat(&mut client).await;
    }
    let phase = Phase::decode(&mut &client.read(2).await[..]).unwrap();
    assert_eq!(u32::from(phase.phase), PHASE_SELECT);
    select_first_character(&mut client).await;
    let loading = Phase::decode(&mut &client.read(2).await[..]).unwrap();
    assert_eq!(u32::from(loading.phase), PHASE_LOADING);
}
