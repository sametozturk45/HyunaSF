//! Two Rust client cores in one world: seeing each other, walking, speaking, leaving.

#[path = "../common/mod.rs"]
mod common;
use common::*;
use hyunasf_client::events::ServerEvent;

#[tokio::test]
async fn players_that_enter_in_sight_of_each_other_see_each_other() {
    let (_first_socket, _task, _requests, context) = connect_full(ServiceRole::GameChannelCore, None).await;
    let (mut first, first_character) = enter_game_as_core(&context).await;
    let (mut second, second_character) = enter_game_as_core(&context).await;
    assert_ne!(first_character.vid, second_character.vid);

    // The first player is told about the newcomer; the newcomer about the first player.
    let seen_by_first = wait_for_event(&mut first, |event| if let ServerEvent::CharacterAdded(add) = event { (add.vid != first_character.vid).then_some(add.vid) } else { None }).await;
    let seen_by_second = wait_for_event(&mut second, |event| if let ServerEvent::CharacterAdded(add) = event { (add.vid != second_character.vid).then_some(add.vid) } else { None }).await;
    assert_eq!((seen_by_first, seen_by_second), (second_character.vid, first_character.vid));
}

#[tokio::test]
async fn a_step_of_one_client_is_shown_to_the_other() {
    let (_socket, _task, _requests, context) = connect_full(ServiceRole::GameChannelCore, None).await;
    let (mut first, first_character) = enter_game_as_core(&context).await;
    let (mut second, _) = enter_game_as_core(&context).await;

    first.send_move(1, 0, 9, 1300, 1000, 5_000).await.unwrap();
    let step = wait_for_event(&mut second, |event| if let ServerEvent::CharacterMoved(step) = event { (step.vid == first_character.vid).then_some(step) } else { None }).await;
    assert_eq!((step.x, step.y, step.rot, step.time, step.duration), (1300, 1000, 9, 5_000, 1_000), "300 units at the default pace of 300 units a second");
}

#[tokio::test]
async fn what_one_client_says_is_heard_by_both() {
    let (_socket, _task, _requests, context) = connect_full(ServiceRole::GameChannelCore, None).await;
    let (mut first, first_character) = enter_game_as_core(&context).await;
    let (mut second, _) = enter_game_as_core(&context).await;

    first.send_chat(chat::CHAT_TYPE_TALKING, "hello").await.unwrap();
    for connection in [&mut first, &mut second] {
        let heard = wait_for_event(connection, |event| if let ServerEvent::Chat(message) = event { Some(message) } else { None }).await;
        assert_eq!((heard.speaker_vid, heard.text.as_str()), (first_character.vid, "hero : hello"));
    }
}

#[tokio::test]
async fn a_client_that_disconnects_vanishes_from_the_other_screen() {
    let (_socket, _task, _requests, context) = connect_full(ServiceRole::GameChannelCore, None).await;
    let (first, first_character) = enter_game_as_core(&context).await;
    let (mut second, _) = enter_game_as_core(&context).await;

    drop(first);
    let gone = wait_for_event(&mut second, |event| if let ServerEvent::CharacterRemoved { vid } = event { Some(vid) } else { None }).await;
    assert_eq!(gone, first_character.vid);
}
