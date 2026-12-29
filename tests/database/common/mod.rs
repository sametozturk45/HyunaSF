//! Shared helpers for the end-to-end tests: an in-process db server and framed TCP test peers.
#![allow(dead_code)]

pub mod characters;

use std::net::SocketAddr;
use std::sync::Arc;
use std::time::Duration;

use bytes::{Buf, Bytes};
use futures::{SinkExt, StreamExt};
use hyunasf_db_service::config::DbServiceConfig;
use hyunasf_db_service::database::DatabasePools;
use hyunasf_db_service::dispatch::HandlerRegistry;
use hyunasf_db_service::boot::BootData;
use hyunasf_db_service::handlers::character::PlayerCacheLogoutListener;
use hyunasf_db_service::handlers::event_flag::EventFlagSetupListener;
use hyunasf_db_service::handlers::{self, boot::ItemRangeReturnListener, login::LoginSessionListener};
use hyunasf_common::config::SqlEndpoint;
use hyunasf_db_service::game_log::{GameLog, QUEUE_LENGTH, run_writer};
use hyunasf_db_service::presence::PresenceListener;
use hyunasf_db_service::repository::game_log::GameLogRepository;
use hyunasf_db_service::server::DbServer;
use hyunasf_management::session::ManagementKey;
use hyunasf_db_service::state::{DbState, PeerLifecycleListener};
use hyunasf_protocol::db_frame::{DbFrame, DbFrameCodec};
use hyunasf_protocol::generated::game_to_db::Setup;
use hyunasf_protocol::generated::headers::{db_to_game, game_to_db};
use hyunasf_protocol::generated::tables::MapLocation;
use hyunasf_protocol::wire::{FixedCString, WireCodec};
use tokio::net::{TcpListener, TcpStream};
use tokio_util::codec::Framed;

pub const IO_TIMEOUT: Duration = Duration::from_secs(5);
pub const SILENCE_WINDOW: Duration = Duration::from_millis(200);

pub struct TestServer {
    pub address: SocketAddr,
    pub state: Arc<DbState>,
}

/// Starts a db server on an ephemeral port. `pools` decides whether SQL is available.
/// Installs the log subscriber once; `RUST_LOG=debug` makes failing flows readable.
fn init_test_logging() {
    static ONCE: std::sync::Once = std::sync::Once::new();
    ONCE.call_once(|| hyunasf_common::telemetry::init_telemetry("warn"));
}

pub async fn start_server_with(
    config: DbServiceConfig,
    pools: DatabasePools,
    extra_registrations: impl FnOnce(&mut HandlerRegistry),
    listeners: Vec<Arc<dyn PeerLifecycleListener>>,
) -> TestServer {
    start_server_with_log(config, pools, GameLog::default(), extra_registrations, listeners).await
}

async fn start_server_with_log(
    config: DbServiceConfig,
    pools: DatabasePools,
    game_log: GameLog,
    extra_registrations: impl FnOnce(&mut HandlerRegistry),
    listeners: Vec<Arc<dyn PeerLifecycleListener>>,
) -> TestServer {
    init_test_logging();
    let state = listeners.into_iter().fold(DbState::new(config, pools).with_game_log(game_log), DbState::with_peer_listener);
    let logout_listener = Arc::new(PlayerCacheLogoutListener::new(state.cache.clone()));
    let state = Arc::new(state.with_account_listener(logout_listener));
    let mut registry = HandlerRegistry::new();
    handlers::register_all(&mut registry);
    extra_registrations(&mut registry);

    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = listener.local_addr().unwrap();
    let server = DbServer::new(Arc::clone(&state), registry);
    tokio::spawn(async move { server.run(listener).await });
    TestServer { address, state }
}

/// Server without a reachable database (lazy pools); for packets that never query.
pub async fn start_server(extra_registrations: impl FnOnce(&mut HandlerRegistry), listeners: Vec<Arc<dyn PeerLifecycleListener>>) -> TestServer {
    let config = DbServiceConfig::for_tests();
    let pools = DatabasePools::lazy(&config);
    start_server_with(config, pools, extra_registrations, listeners).await
}

/// Like [`start_server`] with a log nobody writes: returns the rows that were recorded.
pub async fn start_server_watching_the_log(listeners: Vec<Arc<dyn PeerLifecycleListener>>) -> (TestServer, tokio::sync::mpsc::Receiver<hyunasf_db_service::game_log::LogRow>) {
    let config = DbServiceConfig::for_tests();
    let pools = DatabasePools::lazy(&config);
    let (game_log, rows) = GameLog::new(QUEUE_LENGTH);
    (start_server_with_log(config, pools, game_log, |_| {}, listeners).await, rows)
}

/// Server wired to the real MariaDB named by `HYUNASF_TEST_DB_PORT` (see `tools/test-db.sh`),
/// with the same listeners `main` installs.
pub async fn start_server_with_database() -> TestServer {
    start_server_with_database_and_listeners(vec![Arc::new(LoginSessionListener)]).await
}

/// Like [`start_server_with_database`] plus the event flag replay `main` installs: the flags are loaded
/// from SQL and every core that sets up receives them.
pub async fn start_server_with_event_flags() -> TestServer {
    let server = start_server_with_database_and_listeners(vec![
        Arc::new(LoginSessionListener),
        Arc::new(hyunasf_db_service::handlers::priv_handlers::PrivSetupListener),
        Arc::new(EventFlagSetupListener),
    ])
    .await;
    server.state.load_event_flags().await.expect("event flags load");
    server
}

/// Like [`start_server_with_database`] plus the replay of running wars and declarations to registering cores.
pub async fn start_server_with_war_replay() -> TestServer {
    start_server_with_database_and_listeners(vec![Arc::new(LoginSessionListener), Arc::new(hyunasf_db_service::handlers::guild_war::GuildWarSetupListener)]).await
}

/// Like [`start_server_with_database`] plus the replay of couples and running weddings to registering cores.
pub async fn start_server_with_marriages() -> TestServer {
    start_server_with_database_and_listeners(vec![Arc::new(LoginSessionListener), Arc::new(hyunasf_db_service::handlers::marriage::MarriageSetupListener)]).await
}

/// Like [`start_server_with_database`] plus the catalog replay to registering cores.
pub async fn start_server_with_item_shop() -> TestServer {
    start_server_with_database_and_listeners(vec![Arc::new(LoginSessionListener), Arc::new(hyunasf_db_service::handlers::item_shop::ItemShopSetupListener)]).await
}

/// Like [`start_server_with_database`] plus the calendar replay to registering cores.
pub async fn start_server_with_events() -> TestServer {
    start_server_with_database_and_listeners(vec![Arc::new(LoginSessionListener), Arc::new(hyunasf_db_service::handlers::event_manager::EventSetupListener)]).await
}

async fn start_server_with_database_and_listeners(listeners: Vec<Arc<dyn PeerLifecycleListener>>) -> TestServer {
    let config = config_of_the_test_database();
    let pools = DatabasePools::connect(&config).await.expect("test database reachable");
    start_server_with(config, pools, |_| {}, listeners).await
}

/// Like [`start_server_with_database`] with the log database and an open management channel, as `main` does it.
/// Returns the pool of the log database to look at what was written.
pub async fn start_server_with_management(key: &ManagementKey) -> (TestServer, SocketAddr, sqlx::MySqlPool) {
    let config = config_of_the_test_database();
    let pools = DatabasePools::connect(&config).await.expect("test database reachable");
    let endpoint = SqlEndpoint { database: "hyn_log".into(), ..config.log_database.clone() };
    let (game_log, rows) = GameLog::new(QUEUE_LENGTH);
    let (stop, stopped) = tokio::sync::watch::channel(false);
    tokio::spawn(run_writer(game_log.clone(), rows, Arc::new(GameLogRepository::new(&endpoint)), stopped));
    // The writer runs as long as the test.
    std::mem::forget(stop);
    let server = start_server_with_log(config, pools, game_log, |_| {}, vec![Arc::new(PresenceListener), Arc::new(LoginSessionListener)]).await;
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = listener.local_addr().unwrap();
    tokio::spawn(hyunasf_db_service::management::server::run(Arc::clone(&server.state), listener, key.clone()));
    let log_pool = sqlx::MySqlPool::connect_with(hyunasf_common::database::connect_options(&endpoint, Some("utf8mb4"))).await.expect("hyn_log is installed");
    (server, address, log_pool)
}

fn config_of_the_test_database() -> DbServiceConfig {
    let port: u16 = std::env::var("HYUNASF_TEST_DB_PORT").expect("HYUNASF_TEST_DB_PORT must be set (use tools/test-db.sh)").parse().unwrap();
    let mut config = DbServiceConfig::for_tests();
    // Simple, readable rating formulas for the reserved war tests.
    config.poly_power = "lvp + rkp + alv + mc".into();
    config.poly_handicap = "(pA - pB) / 2".into();
    config.proto_dir = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../data/server/proto");
    for (endpoint, database) in [
        (&mut config.account_database, "srv1_account"),
        (&mut config.common_database, "srv1_common"),
        (&mut config.player_database, "srv1_player"),
        (&mut config.log_database, "srv1_log"),
    ] {
        endpoint.host = "127.0.0.1".into();
        endpoint.port = port;
        endpoint.user = "mt2".into();
        endpoint.password = "mt2".into();
        endpoint.database = database.into();
    }
    config
}

/// Like [`start_server_with_database`] plus what `main` does before listening: item id ranges and boot tables.
pub async fn start_server_with_boot_data() -> TestServer {
    let server = start_server_with_database_and_listeners(vec![Arc::new(LoginSessionListener), Arc::new(ItemRangeReturnListener)]).await;
    let config = &server.state.config;
    server.state.item_ids.build(config.item_id_range).await.expect("item id ranges build");
    let data = BootData::load(&server.state.boot_tables, &config.proto_dir).await.expect("boot tables load");
    server.state.set_boot_data(data);
    // The live monarchy and building tables start from the boot tables, as in `main`.
    hyunasf_db_service::handlers::monarch::initialize_monarchy(&server.state);
    hyunasf_db_service::handlers::building::initialize_buildings(&server.state);
    server
}

pub struct TestPeer {
    pub framed: Framed<TcpStream, DbFrameCodec>,
}

impl TestPeer {
    pub async fn connect(server: &TestServer) -> Self {
        let stream = TcpStream::connect(server.address).await.unwrap();
        Self { framed: Framed::new(stream, DbFrameCodec) }
    }

    pub async fn send(&mut self, header: u8, payload: Vec<u8>) {
        self.send_with_handle(header, 0, payload).await;
    }

    pub async fn send_with_handle(&mut self, header: u8, handle: u32, payload: Vec<u8>) {
        self.framed.send(DbFrame { header, handle, payload: Bytes::from(payload) }).await.unwrap();
    }

    pub async fn send_packet<T: WireCodec>(&mut self, header: u8, handle: u32, packet: &T) {
        self.send_with_handle(header, handle, packet.to_wire_bytes()).await;
    }

    pub async fn send_setup(&mut self, setup: &Setup) {
        self.send(game_to_db::SETUP, setup.to_wire_bytes()).await;
    }

    pub async fn receive(&mut self) -> DbFrame {
        tokio::time::timeout(IO_TIMEOUT, self.framed.next()).await.expect("timed out waiting for a frame").expect("connection closed").unwrap()
    }

    pub async fn expect_silence(&mut self) {
        assert!(tokio::time::timeout(SILENCE_WINDOW, self.framed.next()).await.is_err(), "no frame was expected");
    }
}

/// A channel core's `GD_SETUP`.
pub fn game_core_setup(channel: u8, listen_port: u16) -> Setup {
    let mut setup = Setup {
        public_ip: FixedCString::from_text("10.0.0.7"),
        channel,
        listen_port,
        p2p_port: listen_port + 1,
        ..Setup::default()
    };
    setup.maps[0] = i32::from(channel) * 100;
    setup.maps[1] = i32::from(channel) * 100 + 1;
    setup
}

pub fn decode_locations(frame: &DbFrame) -> Vec<MapLocation> {
    assert_eq!(frame.header, db_to_game::MAP_LOCATIONS);
    let mut payload = &frame.payload[..];
    let count = payload.get_u8() as usize;
    assert_eq!(payload.remaining(), count * MapLocation::WIRE_SIZE, "payload length must match the count");
    (0..count).map(|_| MapLocation::decode(&mut payload).unwrap()).collect()
}
