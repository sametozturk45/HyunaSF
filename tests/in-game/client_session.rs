//! The Rust client core walks through every phase against the real game connection (fake db service and accounts).

#[path = "../common/mod.rs"]
mod common;
use common::*;
use hyunasf_client::error::ClientError;
use hyunasf_client::events::ServerEvent;
use std::time::Duration;

const STEP_TIMEOUT: Duration = Duration::from_secs(10);

#[tokio::test]
async fn an_auth_login_returns_the_key_and_a_wrong_password_is_refused() {
    let (_unused, _task, mut requests, context) = connect_full(ServiceRole::Auth, Some(Arc::new(FakeAccounts))).await;
    let mut connection = attach_core_client(&context);
    connection.handshake().await.unwrap();
    let key = tokio::time::timeout(STEP_TIMEOUT, connection.authenticate("known", "secret")).await.unwrap().unwrap();
    assert_eq!(requests.recv().await.unwrap().login_key, key, "the db service got the key the client received");

    let mut refused = attach_core_client(&context);
    refused.handshake().await.unwrap();
    let error = tokio::time::timeout(STEP_TIMEOUT, refused.authenticate("second", "wrong")).await.unwrap().unwrap_err();
    assert!(matches!(error, ClientError::LoginRefused(status) if status == "WRONGPWD"));
}

#[tokio::test]
async fn a_character_goes_from_the_login_key_into_the_game_and_can_talk() {
    let (_unused, _task, _requests, context) = connect_full(ServiceRole::GameChannelCore, None).await;
    let mut connection = attach_core_client(&context);
    connection.handshake().await.unwrap();

    let select = tokio::time::timeout(STEP_TIMEOUT, connection.login_with_key("hero", 111)).await.unwrap().unwrap();
    assert_eq!(select.empire, 2);
    assert_eq!((select.characters.len(), select.characters[0].name.as_str(), select.characters[0].slot), (1, "hero", 0));

    let character = tokio::time::timeout(STEP_TIMEOUT, connection.select_character(0)).await.unwrap().unwrap();
    assert_eq!(character.name, "hero");
    tokio::time::timeout(STEP_TIMEOUT, connection.enter_game()).await.unwrap().unwrap();

    connection.send_chat(chat::CHAT_TYPE_TALKING, "hello").await.unwrap();
    let heard = tokio::time::timeout(STEP_TIMEOUT, async {
        loop {
            if let ServerEvent::Chat(message) = connection.next_event().await.unwrap() {
                return message;
            }
        }
    })
    .await
    .expect("the chat message came back");
    assert_eq!((heard.speaker_vid, heard.text.as_str()), (character.vid, "hero : hello"));
}

#[tokio::test]
async fn a_wrong_login_key_is_refused_at_the_channel() {
    let (_unused, _task, _requests, context) = connect_full(ServiceRole::GameChannelCore, None).await;
    let mut connection = attach_core_client(&context);
    connection.handshake().await.unwrap();
    let error = tokio::time::timeout(STEP_TIMEOUT, connection.login_with_key("hero", 999)).await.unwrap().unwrap_err();
    assert!(matches!(error, ClientError::LoginRefused(status) if status == "NOID"));
}

#[tokio::test]
async fn a_character_is_deleted_only_with_the_code_of_the_account() {
    let (_unused, _task, _requests, context) = connect_full(ServiceRole::GameChannelCore, None).await;
    let mut connection = attach_core_client(&context);
    connection.handshake().await.unwrap();
    tokio::time::timeout(STEP_TIMEOUT, connection.login_with_key("hero", 111)).await.unwrap().unwrap();
    assert!(!tokio::time::timeout(STEP_TIMEOUT, connection.delete_character(0, "0000000")).await.unwrap().unwrap());
    assert!(tokio::time::timeout(STEP_TIMEOUT, connection.delete_character(0, "1234567")).await.unwrap().unwrap());
}
