//! Party packets: per-channel relay and the replay to a late core (no database needed).

mod common;

use std::sync::Arc;

use futures::StreamExt;
use hyunasf_db_service::handlers::party::PartySetupListener;
use hyunasf_protocol::generated::common_packets::{PartyAdd, PartyCreate, PartySetMemberLevel, PartyStateChange};
use hyunasf_protocol::generated::headers::{db_to_game, game_to_db};
use hyunasf_protocol::wire::WireCodec;

use common::{TestPeer, TestServer, game_core_setup, start_server};

/// A core of `channel` that finished its setup, with everything the setup produced consumed.
async fn core(server: &TestServer, channel: u8, port: u16) -> TestPeer {
    let mut peer = TestPeer::connect(server).await;
    peer.send_setup(&game_core_setup(channel, port)).await;
    drain(&mut peer).await;
    peer
}

/// Drops whatever arrives until the connection is quiet for a moment.
async fn drain(peer: &mut TestPeer) {
    while tokio::time::timeout(std::time::Duration::from_millis(150), peer.framed.next()).await.is_ok() {}
}

#[tokio::test]
async fn changes_reach_the_channel_only_and_a_late_core_gets_the_parties() {
    let server = start_server(|_| {}, vec![Arc::new(PartySetupListener)]).await;
    let mut leader_core = core(&server, 1, 30401).await;
    let mut same_channel = core(&server, 1, 30403).await;
    let mut other_channel = core(&server, 2, 30405).await;
    for peer in [&mut leader_core, &mut same_channel, &mut other_channel] {
        drain(peer).await;
    }

    leader_core.send_packet(game_to_db::PARTY_CREATE, 0, &PartyCreate { leader_pid: 10 }).await;
    assert_eq!(same_channel.receive().await.header, db_to_game::PARTY_CREATE);
    leader_core.send_packet(game_to_db::PARTY_CREATE, 0, &PartyCreate { leader_pid: 10 }).await; // duplicate: refused, not relayed
    leader_core.send_packet(game_to_db::PARTY_ADD, 0, &PartyAdd { leader_pid: 10, pid: 11, state: 0 }).await;
    assert_eq!(same_channel.receive().await.header, db_to_game::PARTY_ADD, "the refused duplicate produced nothing in between");
    leader_core.send_packet(game_to_db::PARTY_STATE_CHANGE, 0, &PartyStateChange { leader_pid: 10, pid: 11, role: 3, flag: 1 }).await;
    assert_eq!(same_channel.receive().await.header, db_to_game::PARTY_STATE_CHANGE);

    // The level update goes to the sender as well.
    let level = PartySetMemberLevel { leader_pid: 10, pid: 11, level: 42 };
    leader_core.send_packet(game_to_db::PARTY_SET_MEMBER_LEVEL, 0, &level).await;
    for peer in [&mut leader_core, &mut same_channel] {
        let frame = peer.receive().await;
        assert_eq!(frame.header, db_to_game::PARTY_SET_MEMBER_LEVEL);
        assert_eq!(PartySetMemberLevel::decode(&mut &frame.payload[..]).unwrap(), level);
    }
    leader_core.expect_silence().await;
    other_channel.expect_silence().await;

    // A core that registers later on channel 1 is told about the party; channel 2 is not.
    let mut late = TestPeer::connect(&server).await;
    late.send_setup(&game_core_setup(1, 30407)).await;
    let mut replayed = Vec::new();
    while let Ok(Some(Ok(frame))) = tokio::time::timeout(std::time::Duration::from_millis(300), late.framed.next()).await {
        replayed.push(frame);
    }
    let headers: Vec<u8> = replayed.iter().map(|frame| frame.header).filter(|header| [db_to_game::PARTY_CREATE, db_to_game::PARTY_ADD, db_to_game::PARTY_SET_MEMBER_LEVEL].contains(header)).collect();
    assert_eq!(headers, vec![db_to_game::PARTY_CREATE, db_to_game::PARTY_ADD, db_to_game::PARTY_SET_MEMBER_LEVEL]);
    let add = replayed.iter().find(|frame| frame.header == db_to_game::PARTY_ADD).unwrap();
    assert_eq!(PartyAdd::decode(&mut &add.payload[..]).unwrap(), PartyAdd { leader_pid: 10, pid: 11, state: 3 });
}
