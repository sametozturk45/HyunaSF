//! End-to-end tests of the peer session, dispatch and `GD_SETUP` over real TCP connections.

mod common;

use std::sync::{Arc, Mutex};
use std::time::Duration;

use futures::future::BoxFuture;
use hyunasf_db_service::dispatch::{ExecutionMode, FrameHandler, HandlerContext, HandlerError};
use hyunasf_db_service::state::{DbState, PeerLifecycleListener};
use hyunasf_protocol::db_frame::DbFrame;
use hyunasf_protocol::generated::db_to_game::P2P;
use hyunasf_protocol::generated::game_to_db::Setup;
use hyunasf_protocol::generated::headers::{db_to_game, game_to_db};
use hyunasf_protocol::wire::WireCodec;

use common::{IO_TIMEOUT, TestPeer, decode_locations, game_core_setup, start_server};

/// Test-only packet header, outside the range of real packets.
const TEST_HEADER: u8 = 200;

#[tokio::test]
async fn first_core_receives_only_its_own_location() {
    let server = start_server(|_| {}, vec![]).await;
    let mut core = TestPeer::connect(&server).await;
    core.send_setup(&game_core_setup(1, 30003)).await;

    let locations = decode_locations(&core.receive().await);
    assert_eq!(locations.len(), 1);
    assert_eq!(locations[0].port, 30003);
    assert_eq!(locations[0].channel, 1);
    assert_eq!(locations[0].host.to_text_lossy(), "10.0.0.7");
    assert_eq!(&locations[0].maps[..2], &[100, 101]);
    core.expect_silence().await;
}

#[tokio::test]
async fn newcomer_learns_existing_cores_and_they_learn_the_newcomer() {
    let server = start_server(|_| {}, vec![]).await;
    let mut first = TestPeer::connect(&server).await;
    first.send_setup(&game_core_setup(1, 30003)).await;
    first.receive().await;

    let mut second = TestPeer::connect(&server).await;
    second.send_setup(&game_core_setup(2, 30005)).await;

    // The newcomer receives [existing..., itself].
    let for_newcomer = decode_locations(&second.receive().await);
    assert_eq!(for_newcomer.iter().map(|location| location.port).collect::<Vec<_>>(), vec![30003, 30005]);

    // The existing core is told about the newcomer, then gets its P2P address.
    let announcement = decode_locations(&first.receive().await);
    assert_eq!(announcement.len(), 1);
    assert_eq!((announcement[0].port, announcement[0].channel), (30005, 2));
    let p2p_frame = first.receive().await;
    assert_eq!(p2p_frame.header, db_to_game::P2P);
    let p2p = P2P::decode(&mut &p2p_frame.payload[..]).unwrap();
    assert_eq!((p2p.port, p2p.channel, p2p.host.to_text_lossy().as_str()), (30006, 2, "10.0.0.7"));

    // The newcomer itself gets no P2P packet.
    second.expect_silence().await;
}

#[tokio::test]
async fn locations_are_listed_newest_connection_first() {
    let server = start_server(|_| {}, vec![]).await;
    let mut cores = Vec::new();
    for (channel, port) in [(1u8, 30003u16), (1, 30005), (1, 30007)] {
        let mut core = TestPeer::connect(&server).await;
        core.send_setup(&game_core_setup(channel, port)).await;
        // Wait for the reply so connection order equals set-up order.
        core.receive().await;
        cores.push(core);
    }
    let mut fourth = TestPeer::connect(&server).await;
    fourth.send_setup(&game_core_setup(1, 30009)).await;
    let ports: Vec<u16> = decode_locations(&fourth.receive().await).iter().map(|location| location.port).collect();
    assert_eq!(ports, vec![30007, 30005, 30003, 30009], "original used m_peerList.push_front");
}

#[tokio::test]
async fn peers_that_never_set_up_are_left_alone() {
    let server = start_server(|_| {}, vec![]).await;
    let mut silent = TestPeer::connect(&server).await;
    let mut core = TestPeer::connect(&server).await;
    core.send_setup(&game_core_setup(1, 30003)).await;

    assert_eq!(decode_locations(&core.receive().await).len(), 1, "silent peer must not be listed");
    silent.expect_silence().await;
}

#[tokio::test]
async fn auth_core_claims_the_auth_slot_and_is_not_broadcast() {
    let server = start_server(|_| {}, vec![]).await;
    let mut auth = TestPeer::connect(&server).await;
    let setup = Setup { auth_server: 1, ..Setup::default() };
    auth.send_setup(&setup).await;
    auth.expect_silence().await;
    assert!(server.state.peers.auth_peer().is_some());

    let mut core = TestPeer::connect(&server).await;
    core.send_setup(&game_core_setup(1, 30003)).await;
    assert_eq!(decode_locations(&core.receive().await).len(), 1, "auth core is not a map location");
    auth.expect_silence().await;
}

#[tokio::test]
async fn bad_packets_do_not_close_the_connection() {
    let server = start_server(|_| {}, vec![]).await;
    let mut core = TestPeer::connect(&server).await;
    core.send(77, vec![1, 2, 3]).await; // no handler registered
    core.send(game_to_db::SETUP, vec![1, 2, 3]).await; // truncated setup struct
    core.send_setup(&game_core_setup(1, 30003)).await;
    assert_eq!(decode_locations(&core.receive().await).len(), 1);
}

#[tokio::test]
async fn disconnected_peers_leave_the_registry() {
    let server = start_server(|_| {}, vec![]).await;
    let mut core = TestPeer::connect(&server).await;
    core.send_setup(&game_core_setup(1, 30003)).await;
    core.receive().await;
    assert_eq!(server.state.peers.len(), 1);

    drop(core);
    tokio::time::timeout(IO_TIMEOUT, async {
        while !server.state.peers.is_empty() {
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
    })
    .await
    .expect("peer was not removed after disconnect");

    // A later core no longer sees the departed one.
    let mut next = TestPeer::connect(&server).await;
    next.send_setup(&game_core_setup(1, 30005)).await;
    assert_eq!(decode_locations(&next.receive().await).len(), 1);
}

#[derive(Default)]
struct RecordingListener {
    setups: Mutex<Vec<(u8, usize)>>,
    disconnects: Mutex<usize>,
}

impl PeerLifecycleListener for RecordingListener {
    fn on_peer_setup<'a>(&'a self, _context: &'a HandlerContext, setup: &'a Setup, trailing: &'a [u8]) -> BoxFuture<'a, Result<(), HandlerError>> {
        self.setups.lock().unwrap().push((setup.channel, trailing.len()));
        Box::pin(async { Ok(()) })
    }

    fn on_peer_disconnected<'a>(&'a self, _state: &'a DbState, _peer: &'a hyunasf_db_service::peer::PeerHandle) -> BoxFuture<'a, ()> {
        *self.disconnects.lock().unwrap() += 1;
        Box::pin(async {})
    }
}

#[tokio::test]
async fn lifecycle_listeners_get_setup_trailer_and_disconnect_events() {
    let listener = Arc::new(RecordingListener::default());
    let server = start_server(|_| {}, vec![listener.clone()]).await;
    let mut core = TestPeer::connect(&server).await;

    // Login records follow the setup struct on the wire; listeners receive them untouched.
    let mut payload = game_core_setup(3, 30003).to_wire_bytes();
    payload.extend_from_slice(&[9; 5]);
    core.send(game_to_db::SETUP, payload).await;
    core.receive().await;
    assert_eq!(*listener.setups.lock().unwrap(), vec![(3, 5)]);

    drop(core);
    tokio::time::timeout(IO_TIMEOUT, async {
        while *listener.disconnects.lock().unwrap() == 0 {
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
    })
    .await
    .expect("disconnect listener was not invoked");
}

/// Handler that waits for a delay taken from the first payload byte, then records its id.
struct SlowRecorder {
    mode: ExecutionMode,
    finished: Arc<Mutex<Vec<u8>>>,
}

impl FrameHandler for SlowRecorder {
    fn handle<'a>(&'a self, _context: &'a HandlerContext, frame: DbFrame) -> BoxFuture<'a, Result<(), HandlerError>> {
        let finished = Arc::clone(&self.finished);
        Box::pin(async move {
            let (delay_ms, id) = (frame.payload[0], frame.payload[1]);
            tokio::time::sleep(Duration::from_millis(u64::from(delay_ms))).await;
            finished.lock().unwrap().push(id);
            Ok(())
        })
    }

    fn execution_mode(&self) -> ExecutionMode {
        self.mode
    }
}

async fn run_slow_then_fast(mode: ExecutionMode) -> Vec<u8> {
    let finished = Arc::new(Mutex::new(Vec::new()));
    let recorder = SlowRecorder { mode, finished: Arc::clone(&finished) };
    let server = start_server(|registry| registry.register(TEST_HEADER, recorder), vec![]).await;
    let mut core = TestPeer::connect(&server).await;
    core.send(TEST_HEADER, vec![150, 1]).await; // slow, sent first
    core.send(TEST_HEADER, vec![0, 2]).await; // fast, sent second
    tokio::time::timeout(IO_TIMEOUT, async {
        while finished.lock().unwrap().len() < 2 {
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
    })
    .await
    .unwrap();
    finished.lock().unwrap().clone()
}

#[tokio::test]
async fn sequential_handlers_keep_the_per_peer_frame_order() {
    assert_eq!(run_slow_then_fast(ExecutionMode::Sequential).await, vec![1, 2]);
}

#[tokio::test]
async fn concurrent_handlers_do_not_block_later_frames() {
    assert_eq!(run_slow_then_fast(ExecutionMode::Concurrent).await, vec![2, 1]);
}
