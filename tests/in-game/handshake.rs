//! The handshake of a client with the auth core and the channel cores.

#[path = "../common/mod.rs"]
mod common;
use common::*;

#[tokio::test]
async fn the_handshake_ends_in_an_encrypted_auth_phase_on_the_auth_core() {
    let (mut client, _task) = connect(ServiceRole::Auth).await;
    assert_eq!(complete_handshake(&mut client).await, PHASE_AUTH);
}

#[tokio::test]
async fn a_channel_core_moves_to_the_login_phase() {
    let (mut client, _task) = connect(ServiceRole::GameChannelCore).await;
    assert_eq!(complete_handshake(&mut client).await, PHASE_LOGIN);
}

#[tokio::test]
async fn a_wrong_handshake_id_closes_the_connection() {
    let (mut client, task) = connect(ServiceRole::Auth).await;
    let _ = client.read(2).await;
    let hello = ServerHandshake::decode(&mut &client.read(13).await[..]).unwrap();
    client.send(&handshake_echo(hello.handshake ^ 1, hello.time, 0)).await;
    let phase = Phase::decode(&mut &client.read(2).await[..]).unwrap();
    assert_eq!(u32::from(phase.phase), PHASE_CLOSE);
    assert!(task.await.unwrap().is_ok());
}

#[tokio::test]
async fn a_key_agreement_without_the_clock_handshake_is_refused() {
    let (mut client, task) = connect(ServiceRole::Auth).await;
    client.read(2 + 13).await;
    let answer = KeyAgreement { header: client_to_game::KEY_AGREEMENT, agreed_length: 1, data_length: 1, data: [0; 256] };
    client.send(&answer.to_wire_bytes()).await;
    assert_eq!(client.read(4).await[0], game_to_client::KEY_AGREEMENT_COMPLETED);
    let phase = Phase::decode(&mut &client.read(2).await[..]).unwrap();
    assert_eq!(u32::from(phase.phase), PHASE_CLOSE);
    assert!(task.await.unwrap().is_ok());
}
