//! The Rust client core against the real game connection: handshake, key agreement and the first encrypted phase.

#[path = "../common/mod.rs"]
mod common;
use common::*;
use hyunasf_client::handshake::perform_handshake;
use std::time::Duration;

#[tokio::test]
async fn the_client_core_completes_the_handshake_and_reads_the_encrypted_phase() {
    let (_unused, _task, _requests, context) = connect_full(ServiceRole::GameChannelCore, None).await;
    let mut connection = attach_core_client(&context);

    tokio::time::timeout(Duration::from_secs(10), perform_handshake(&mut connection)).await.expect("handshake timed out").unwrap();

    // The first packet behind the completion packet is encrypted; decoding it proves both sides share the keys.
    let packet = tokio::time::timeout(Duration::from_secs(10), connection.next_packet()).await.expect("no phase packet").unwrap();
    let phase = Phase::decode(&mut &packet[..]).unwrap();
    assert_eq!((phase.header, u32::from(phase.phase)), (game_to_client::PHASE, PHASE_LOGIN));
}
