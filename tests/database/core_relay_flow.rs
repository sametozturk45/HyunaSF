//! Whispers and parties of players on different cores, passed on by the db service. The server of these tests has no database it
//! could reach and its log is watched: nothing of what is passed on may be kept.

mod common;
use common::*;

use std::sync::Arc;

use futures::future::BoxFuture;
use hyunasf_common::config::LegacyConfig;
use hyunasf_db_service::dispatch::{FrameHandler, HandlerContext, HandlerError};
use hyunasf_db_service::handlers::party::PartySetupListener;
use hyunasf_db_service::presence::PresenceListener;
use hyunasf_game_service::block_mode::BlockMode;
use hyunasf_game_service::db_client::DbClient;
use hyunasf_game_service::db_link::run_db_link;
use hyunasf_game_service::party::Candidate;
use hyunasf_game_service::party_link;
use hyunasf_game_service::service_config::{GameServiceConfig, ServiceRole};
use hyunasf_game_service::service_context::ServiceContext;
use hyunasf_protocol::core_relay::headers::{DB_TO_GAME_RELAY, GAME_TO_DB_RELAY};
use hyunasf_protocol::core_relay::{RelayDelivery, RelayRequest, RelayedWhisper, WhisperRefusal};
use hyunasf_protocol::db_frame::DbFrame;
use hyunasf_protocol::game_events::headers::GAME_TO_DB_PRESENCE;
use hyunasf_protocol::game_events::{CharacterPresence, PresenceChange};
use hyunasf_protocol::message_codec::{MessageCodec, Packed};
use hyunasf_protocol::generated::game_to_client::PartyAdd;
use hyunasf_protocol::generated::headers::{game_to_client, game_to_db};
use hyunasf_protocol::wire::{FixedCString, WireCodec};
use tokio::sync::Semaphore;

/// A header no packet uses: its handler waits until the test lets it go, like a save the database is slow with.
const SLOW: u8 = 239;

struct SlowHandler(Arc<Semaphore>);

impl FrameHandler for SlowHandler {
    fn handle<'a>(&'a self, context: &'a HandlerContext, frame: DbFrame) -> BoxFuture<'a, Result<(), HandlerError>> {
        Box::pin(async move {
            self.0.acquire().await.expect("never closed").forget();
            context.peer.send_empty(SLOW, frame.handle);
            Ok(())
        })
    }
}

async fn enter(server: &TestServer, core: &mut TestPeer, player_id: u32, name: &str) {
    let character = CharacterPresence { player_id, character_name: name.into(), ..CharacterPresence::default() };
    core.send(GAME_TO_DB_PRESENCE, PresenceChange::InGame { character }.to_message_bytes()).await;
    while server.state.presence.find(player_id).is_none() {
        tokio::task::yield_now().await;
    }
}

fn whisper_to(name: &[u8], packet: &[u8]) -> RelayedWhisper {
    RelayedWhisper { target_name: Packed(FixedCString::from_bytes(name)), packet: packet.to_vec() }
}

async fn send(core: &mut TestPeer, handle: u32, request: RelayRequest) {
    core.send_with_handle(GAME_TO_DB_RELAY, handle, request.to_message_bytes()).await;
}

async fn receive(core: &mut TestPeer) -> (u32, RelayDelivery) {
    let frame = core.receive().await;
    assert_eq!(frame.header, DB_TO_GAME_RELAY);
    (frame.handle, RelayDelivery::from_message_bytes(&frame.payload).unwrap())
}

#[tokio::test]
async fn a_whisper_reaches_the_core_of_its_addressee_and_a_refusal_comes_back() {
    let server = start_server(|_| {}, vec![Arc::new(PresenceListener)]).await;
    let (mut first, mut second) = (TestPeer::connect(&server).await, TestPeer::connect(&server).await);
    enter(&server, &mut first, 1, "hero").await;
    // The core reports names as text, the client writes them in windows-1254.
    enter(&server, &mut second, 2, "İsmail").await;
    let whisper = whisper_to(b"\xDDsmail", b"hello");
    send(&mut first, 77, RelayRequest::Whisper { whisper: whisper.clone() }).await;
    let (handle, delivery) = receive(&mut second).await;
    let RelayDelivery::Whisper { sender, whisper: delivered } = delivery else { panic!("{delivery:?}") };
    assert_eq!((handle, sender.handle, &delivered), (0, 77, &whisper));

    let refusal = WhisperRefusal::TargetBlocks;
    send(&mut second, 0, RelayRequest::WhisperRefused { sender, target_name: whisper.target_name.clone(), refusal }).await;
    assert_eq!(receive(&mut first).await, (77, RelayDelivery::WhisperRefused { target_name: whisper.target_name, refusal }));
    second.expect_silence().await;
}

#[tokio::test]
async fn a_whisper_to_nobody_is_answered_at_once() {
    let server = start_server(|_| {}, vec![Arc::new(PresenceListener)]).await;
    let (mut first, mut second) = (TestPeer::connect(&server).await, TestPeer::connect(&server).await);
    enter(&server, &mut first, 1, "leaving").await;
    enter(&server, &mut second, 2, "gone").await;
    drop(second);
    while server.state.presence.find(2).is_some() {
        tokio::task::yield_now().await;
    }
    // Never there, not there any more, and reported by the asking core itself, which did not find it.
    for name in [&b"stranger"[..], b"gone", b"leaving"] {
        let whisper = whisper_to(name, b"hello");
        send(&mut first, 5, RelayRequest::Whisper { whisper: whisper.clone() }).await;
        assert_eq!(receive(&mut first).await, (5, RelayDelivery::WhisperRefused { target_name: whisper.target_name, refusal: WhisperRefusal::NotInGame }));
    }
}

#[tokio::test]
async fn whispers_pass_a_slow_save_in_their_order() {
    let gate = Arc::new(Semaphore::new(0));
    let slow = SlowHandler(Arc::clone(&gate));
    let server = start_server(|registry| registry.register(SLOW, slow), vec![Arc::new(PresenceListener)]).await;
    let (mut first, mut second) = (TestPeer::connect(&server).await, TestPeer::connect(&server).await);
    enter(&server, &mut second, 2, "friend").await;
    first.send_with_handle(SLOW, 1, Vec::new()).await;
    first.send_with_handle(SLOW, 2, Vec::new()).await;
    for number in 0..50u8 {
        send(&mut first, 9, RelayRequest::Whisper { whisper: whisper_to(b"friend", &[number]) }).await;
    }
    for number in 0..50u8 {
        let (_, delivery) = receive(&mut second).await;
        assert!(matches!(&delivery, RelayDelivery::Whisper { whisper, .. } if whisper.packet == [number]), "{number}: {delivery:?}");
    }
    // The slow ones are still waiting, and keep their own order.
    first.expect_silence().await;
    gate.add_permits(2);
    assert_eq!((first.receive().await.handle, first.receive().await.handle), (1, 2));
}

#[tokio::test]
async fn nothing_of_a_whisper_is_written_to_the_log() {
    let (server, mut rows) = start_server_watching_the_log(vec![Arc::new(PresenceListener)]).await;
    let (mut first, mut second) = (TestPeer::connect(&server).await, TestPeer::connect(&server).await);
    enter(&server, &mut second, 2, "friend").await;
    send(&mut first, 9, RelayRequest::Whisper { whisper: whisper_to(b"friend", b"secret") }).await;
    receive(&mut second).await;
    assert!(rows.try_recv().is_err());
}

/// A game core with its real link to the db service and no players yet.
async fn start_core(server: &TestServer) -> Arc<ServiceContext> {
    let (db, outbound) = DbClient::new();
    let context = Arc::new(ServiceContext {
        // Not a channel core: that one asks for the boot tables, which take a database.
        role: ServiceRole::Auth,
        channel: 1,
        proxy_address: None,
        db,
        accounts: None,
        sessions: Arc::default(),
        regions: Arc::default(),
        locations: Arc::default(),
        map_instances: Arc::default(),
        dungeon_runs: Arc::default(),
        dungeons: Arc::default(),
        tables: Arc::default(),
        commands: Arc::default(),
        emotions: Arc::default(),
        item_ids: Arc::default(),
        world: Arc::default(),
        population: Arc::default(),
        item_uses: Arc::default(),
        ground_items: Arc::default(),
        trades: Arc::default(),
        parties: Arc::default(),
        drop_tables: Arc::default(),
        treasure_chests: Arc::default(),
        quests: None,
        vid_counter: Default::default(),
    });
    let config = LegacyConfig::parse("AUTH_SERVER: master\nHOSTNAME: core\nCHANNEL: 1\nPORT: 1\nP2P_PORT: 2\nDB_ADDR: db\nDB_PORT: 3\n");
    let config = GameServiceConfig::from_legacy(&config).unwrap();
    let stream = tokio::net::TcpStream::connect(server.address).await.unwrap();
    let link_context = Arc::clone(&context);
    tokio::spawn(async move { run_db_link(stream, &config, &link_context, outbound).await });
    context
}

#[tokio::test]
async fn two_cores_whisper_over_their_links() {
    let server = start_server(|_| {}, vec![Arc::new(PresenceListener)]).await;
    let (first, second) = (start_core(&server).await, start_core(&server).await);
    let (_member, mut inbox) = second.world.join(1, "friend", 1, 0, 0, Vec::new());
    let character = CharacterPresence { player_id: 2, character_name: "friend".into(), ..CharacterPresence::default() };
    second.db.send_frame(DbFrame { header: GAME_TO_DB_PRESENCE, handle: 0, payload: PresenceChange::InGame { character }.to_message_bytes().into() });
    while server.state.presence.find(2).is_none() {
        tokio::task::yield_now().await;
    }

    let mut sender = first.db.open_session();
    let whisper = whisper_to(b"friend", b"hello");
    let request = RelayRequest::Whisper { whisper: whisper.clone() };
    sender.send(GAME_TO_DB_RELAY, request.to_message_bytes().into());
    assert_eq!(tokio::time::timeout(IO_TIMEOUT, inbox.recv()).await.unwrap(), Some(b"hello".to_vec()));

    second.world.update_block_mode(1, BlockMode::WHISPER);
    sender.send(GAME_TO_DB_RELAY, request.to_message_bytes().into());
    let answer = tokio::time::timeout(IO_TIMEOUT, sender.inbox.recv()).await.unwrap().unwrap();
    assert_eq!(RelayDelivery::from_message_bytes(&answer.payload), Ok(RelayDelivery::WhisperRefused { target_name: whisper.target_name, refusal: WhisperRefusal::TargetBlocks }));
    assert!(inbox.try_recv().is_err());
}

fn party_player(player_id: u32, name: &str) -> Candidate {
    Candidate { vid: player_id * 10, player_id, name: FixedCString::from_text(name), empire: 1, level: 50, map_index: 1, ..Candidate::default() }
}

fn report(core: &ServiceContext, change: PresenceChange) {
    core.db.send_frame(DbFrame { header: GAME_TO_DB_PRESENCE, handle: 0, payload: change.to_message_bytes().into() });
}

/// Reads the packets of a player until its party shows this member with this name.
async fn sees_member(inbox: &mut tokio::sync::mpsc::UnboundedReceiver<Vec<u8>>, player_id: u32, name: &str) {
    loop {
        let packet = tokio::time::timeout(IO_TIMEOUT, inbox.recv()).await.expect("a packet was expected").unwrap();
        if packet[0] == game_to_client::PARTY_ADD {
            let add = PartyAdd::decode(&mut &packet[..]).unwrap();
            if (add.pid, add.name.to_text_lossy().as_str()) == (player_id, name) {
                return;
            }
        }
    }
}

async fn knows_party_of(core: &ServiceContext, player_id: u32) {
    while core.parties.lock().unwrap().leader_of(player_id).is_none() {
        tokio::task::yield_now().await;
    }
}

/// [`start_core`] that says it hosts maps of channel 1.
async fn start_channel_core(server: &TestServer, port: u16) -> Arc<ServiceContext> {
    let core = start_core(server).await;
    core.db.send_frame(DbFrame { header: game_to_db::SETUP, handle: 0, payload: game_core_setup(1, port).to_wire_bytes().into() });
    core
}

#[tokio::test]
async fn a_party_lives_on_over_two_cores() {
    tokio::time::timeout(IO_TIMEOUT * 3, party_over_two_cores()).await.expect("a core did not hear of the party");
}

async fn party_over_two_cores() {
    let server = start_server(|_| {}, vec![Arc::new(PresenceListener), Arc::new(PartySetupListener)]).await;
    let (first, second) = (start_channel_core(&server, 30401).await, start_channel_core(&server, 30403).await);
    let (leader, friend) = (party_player(1, "leader"), party_player(2, "friend"));
    for player in [&leader, &friend] {
        let character = CharacterPresence { player_id: player.player_id, character_name: player.name.to_text_lossy(), ..CharacterPresence::default() };
        report(&first, PresenceChange::InGame { character });
    }
    let (_leader_member, mut leader_inbox) = first.world.join(leader.vid, "leader", 1, 0, 0, Vec::new());
    party_link::change(&first, |parties| parties.invite(&leader, &friend, 0));
    party_link::change(&first, |parties| parties.answer_invitation(&friend, Some(&leader), true, 0));
    knows_party_of(&second, 2).await;

    // The friend goes to the other core: there it finds the party, with the name of the leader.
    party_link::change(&first, |parties| parties.leave_game(2, friend.vid, 0));
    sees_member(&mut leader_inbox, 2, "").await;
    let (_friend_member, mut friend_inbox) = second.world.join(55, "friend", 1, 0, 0, Vec::new());
    let character = CharacterPresence { player_id: 2, character_name: "friend".into(), ..CharacterPresence::default() };
    party_link::change(&second, |parties| parties.enter(&Candidate { vid: 55, ..friend }, 0));
    report(&second, PresenceChange::InGame { character });
    sees_member(&mut leader_inbox, 2, "friend").await;
    sees_member(&mut friend_inbox, 1, "leader").await;

    let line = RelayRequest::PartyChat { leader_id: 1, packet: b"leader : hi".to_vec() };
    first.db.send_frame(DbFrame { header: GAME_TO_DB_RELAY, handle: 0, payload: line.to_message_bytes().into() });
    while tokio::time::timeout(IO_TIMEOUT, friend_inbox.recv()).await.unwrap().unwrap() != b"leader : hi" {}

    // A core that starts later learns of the party and who of it is there.
    let third = start_channel_core(&server, 30405).await;
    knows_party_of(&third, 2).await;
    let (_watcher, mut third_inbox) = third.world.join(77, "leader", 1, 0, 0, Vec::new());
    party_link::change(&third, |parties| parties.enter(&Candidate { vid: 77, ..leader.clone() }, 0));
    sees_member(&mut third_inbox, 2, "friend").await;

    // The leader leaves the game and ends the party on its way back: everybody hears of it.
    report(&first, PresenceChange::Left { player_id: 1 });
    sees_member(&mut friend_inbox, 1, "").await;
    party_link::change(&first, |parties| parties.remove(&leader, 1, 0));
    while [&second, &third].into_iter().any(|core| core.parties.lock().unwrap().is_member(2)) {
        tokio::task::yield_now().await;
    }
}
