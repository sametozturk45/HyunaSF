//! Login, logout and account packets against a real MariaDB seeded with the project data.
//! Run with `tools/test-db.sh`; the tests are ignored in plain `cargo test` runs.
//!
//! Every test touches different accounts/characters, so they can run in parallel on one database.
//! Seed data: account 1 `admin` (characters 1,2,5,6), account 2 `kaze` (character 3),
//! account 3 `kaze1` (character 4).

mod common;

use hyunasf_protocol::db_frame::DbFrame;
use hyunasf_protocol::generated::common_packets::{DC, LoginOnSetup};
use hyunasf_protocol::generated::db_to_game::{ChangeName as ChangeNameReply, LoginAlready};
use hyunasf_protocol::generated::game_to_db::{AuthLogin, ChangeName, LoginByKey};
use hyunasf_protocol::generated::headers::{db_to_game, game_to_db};
use hyunasf_protocol::generated::tables::{AccountTable, EmpireSelectPacket, LogoutPacket, PlayerCountPacket};
use hyunasf_protocol::wire::{FixedCString, WireCodec};
use sqlx::Row;

use common::{TestPeer, TestServer, game_core_setup, start_server_with_database};

const CLIENT_KEY: [u32; 4] = [11, 22, 33, 44];

async fn core_peer(server: &TestServer, channel: u8, port: u16) -> TestPeer {
    let mut core = TestPeer::connect(server).await;
    core.send_setup(&game_core_setup(channel, port)).await;
    core.receive().await; // DG_MAP_LOCATIONS
    core
}

async fn auth_login(core: &mut TestPeer, account_id: u32, login: &str, login_key: u32) {
    let request = AuthLogin {
        id: account_id,
        login_key,
        login: FixedCString::from_text(login),
        client_key: CLIENT_KEY,
        ..AuthLogin::default()
    };
    core.send_packet(game_to_db::AUTH_LOGIN, 7, &request).await;
    let reply = core.receive().await;
    assert_eq!((reply.header, reply.handle, &reply.payload[..]), (db_to_game::AUTH_LOGIN, 7, &[1u8][..]));
}

async fn login_by_key(core: &mut TestPeer, login: &str, login_key: u32, client_key: [u32; 4]) -> DbFrame {
    let request = LoginByKey { login: FixedCString::from_text(login), login_key, client_key, ip: FixedCString::from_text("203.0.113.5") };
    core.send_packet(game_to_db::LOGIN_BY_KEY, 9, &request).await;
    let reply = core.receive().await;
    assert_eq!(reply.handle, 9, "replies carry the request handle");
    reply
}

fn decode_account(frame: &DbFrame) -> AccountTable {
    assert_eq!(frame.header, db_to_game::LOGIN_SUCCESS);
    AccountTable::decode(&mut &frame.payload[..]).unwrap()
}

#[tokio::test]
#[ignore = "needs MariaDB: run tools/test-db.sh"]
async fn login_by_key_returns_the_account_and_its_character_list() {
    let server = start_server_with_database().await;
    let mut core = core_peer(&server, 1, 30003).await;
    auth_login(&mut core, 1, "Admin", 1001).await; // mixed case: the login is normalised

    let account = decode_account(&login_by_key(&mut core, " ADMIN ", 1001, CLIENT_KEY).await);
    assert_eq!(account.id, 1);
    assert_eq!(account.login.to_text_lossy(), "admin");
    assert_eq!(account.status.to_text_lossy(), "OK");
    assert_eq!(account.empire, 3);

    let slots: Vec<(u32, String)> = account.players.iter().map(|player| (player.id, player.name.to_text_lossy())).collect();
    assert_eq!(
        slots,
        vec![(1, "[SA]Admin".into()), (2, "sdfh".into()), (5, "test".into()), (6, "afsdgasd".into()), (0, String::new())]
    );
    assert_eq!(account.players[2].job, 5, "job column is carried over");
    assert!(server.state.logins.is_logon("admin"));
}

#[tokio::test]
#[ignore = "needs MariaDB: run tools/test-db.sh"]
async fn invalid_credentials_are_rejected() {
    let server = start_server_with_database().await;
    let mut core = core_peer(&server, 1, 30003).await;
    auth_login(&mut core, 2, "kaze", 2002).await;

    for (label, login, key, client_key) in [
        ("unknown key", "kaze", 9999, CLIENT_KEY),
        ("wrong login", "kaze1", 2002, CLIENT_KEY),
        ("wrong client key", "kaze", 2002, [0, 0, 0, 1]),
    ] {
        let reply = login_by_key(&mut core, login, key, client_key).await;
        assert_eq!(reply.header, db_to_game::LOGIN_NOT_EXIST, "{label}");
        assert!(reply.payload.is_empty());
    }
    assert!(!server.state.logins.is_logon("kaze"), "a rejected attempt must not log the account on");
    // The right credentials still work afterwards.
    assert_eq!(login_by_key(&mut core, "kaze", 2002, CLIENT_KEY).await.header, db_to_game::LOGIN_SUCCESS);
}

#[tokio::test]
#[ignore = "needs MariaDB: run tools/test-db.sh"]
async fn a_second_login_is_refused_until_logout() {
    let server = start_server_with_database().await;
    let mut core = core_peer(&server, 1, 30003).await;
    auth_login(&mut core, 3, "kaze1", 3003).await;
    assert_eq!(login_by_key(&mut core, "kaze1", 3003, CLIENT_KEY).await.header, db_to_game::LOGIN_SUCCESS);

    let again = login_by_key(&mut core, "kaze1", 3003, CLIENT_KEY).await;
    assert_eq!(again.header, db_to_game::LOGIN_ALREADY);
    assert_eq!(LoginAlready::decode(&mut &again.payload[..]).unwrap().login.to_text_lossy(), "kaze1");

    let logout = LogoutPacket { login: FixedCString::from_text("kaze1"), ..LogoutPacket::default() };
    core.send_packet(game_to_db::LOGOUT, 0, &logout).await;
    // The logout has no reply; the next request proves it was processed (frames are sequential).
    assert_eq!(login_by_key(&mut core, "kaze1", 3003, CLIENT_KEY).await.header, db_to_game::LOGIN_SUCCESS);
}

#[tokio::test]
#[ignore = "needs MariaDB: run tools/test-db.sh"]
async fn dc_forgets_the_login_key() {
    let server = start_server_with_database().await;
    let mut core = core_peer(&server, 1, 30003).await;
    auth_login(&mut core, 2, "kaze", 4004).await;

    core.send_packet(game_to_db::DC, 0, &DC { login: FixedCString::from_text("kaze") }).await;
    assert_eq!(login_by_key(&mut core, "kaze", 4004, CLIENT_KEY).await.header, db_to_game::LOGIN_NOT_EXIST);
}

#[tokio::test]
#[ignore = "needs MariaDB: run tools/test-db.sh"]
async fn accounts_logged_on_through_a_dropped_core_can_log_in_again() {
    let server = start_server_with_database().await;
    let mut first_core = core_peer(&server, 1, 30003).await;
    auth_login(&mut first_core, 3, "kaze1", 5005).await;
    assert_eq!(login_by_key(&mut first_core, "kaze1", 5005, CLIENT_KEY).await.header, db_to_game::LOGIN_SUCCESS);
    drop(first_core);

    // Once the db noticed the disconnect, another core can take the account.
    let mut second_core = core_peer(&server, 1, 30005).await;
    tokio::time::timeout(common::IO_TIMEOUT, async {
        loop {
            if !server.state.logins.is_logon("kaze1") {
                break;
            }
            tokio::time::sleep(std::time::Duration::from_millis(10)).await;
        }
    })
    .await
    .expect("logon was not released after the core disconnected");
    assert_eq!(login_by_key(&mut second_core, "kaze1", 5005, CLIENT_KEY).await.header, db_to_game::LOGIN_SUCCESS);
}

#[tokio::test]
#[ignore = "needs MariaDB: run tools/test-db.sh"]
async fn a_restarted_core_replays_its_logged_on_accounts() {
    let server = start_server_with_database().await;
    let mut core = TestPeer::connect(&server).await;

    // GD_SETUP followed by one login record, as a core announces after reconnecting to the db.
    let mut setup = game_core_setup(1, 30003);
    setup.login_count = 1;
    let record = LoginOnSetup {
        id: 2,
        login: FixedCString::from_text("Kaze"),
        host: FixedCString::from_text("198.51.100.4"),
        login_key: 6006,
        client_key: CLIENT_KEY,
        ..LoginOnSetup::default()
    };
    let mut payload = setup.to_wire_bytes();
    payload.extend(record.to_wire_bytes());
    core.send(game_to_db::SETUP, payload).await;
    core.receive().await;

    assert!(server.state.logins.is_logon("kaze"), "the replayed account counts as logged on");
    // A client trying to log in with that account's key is told it is already playing.
    let reply = login_by_key(&mut core, "kaze", 6006, CLIENT_KEY).await;
    assert_eq!(reply.header, db_to_game::LOGIN_ALREADY);
}

#[tokio::test]
#[ignore = "needs MariaDB: run tools/test-db.sh"]
async fn accounts_without_a_player_index_get_one_created() {
    let server = start_server_with_database().await;
    let mut core = core_peer(&server, 1, 30003).await;
    auth_login(&mut core, 90_001, "newbie", 7007).await;

    let account = decode_account(&login_by_key(&mut core, "newbie", 7007, CLIENT_KEY).await);
    assert_eq!(account.id, 90_001);
    assert!(account.players.iter().all(|player| player.id == 0), "no characters yet");
    let rows: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM player_index WHERE id = 90001").fetch_one(&server.state.pools.player).await.unwrap();
    assert_eq!(rows, 1, "the empty slot row was created");
}

#[tokio::test]
#[ignore = "needs MariaDB: run tools/test-db.sh"]
async fn empire_selection_moves_the_characters_to_the_capital() {
    let server = start_server_with_database().await;
    let mut core = core_peer(&server, 1, 30003).await;

    // Account 2 owns character 3.
    core.send_packet(game_to_db::EMPIRE_SELECT, 5, &EmpireSelectPacket { account_id: 2, empire: 2 }).await;
    let reply = core.receive().await;
    assert_eq!((reply.header, reply.handle, &reply.payload[..]), (db_to_game::EMPIRE_SELECT, 5, &[2u8][..]));

    let empire: i64 = sqlx::query_scalar("SELECT CAST(empire AS SIGNED) FROM player_index WHERE id = 2").fetch_one(&server.state.pools.player).await.unwrap();
    assert_eq!(empire, 2);
    let row = sqlx::query("SELECT CAST(map_index AS SIGNED), CAST(x AS SIGNED), CAST(y AS SIGNED) FROM player WHERE id = 3")
        .fetch_one(&server.state.pools.player)
        .await
        .unwrap();
    assert_eq!((row.get::<i64, _>(0), row.get::<i64, _>(1), row.get::<i64, _>(2)), (21, 55_700, 157_900));

    // An invalid empire changes nothing and is not answered.
    core.send_packet(game_to_db::EMPIRE_SELECT, 6, &EmpireSelectPacket { account_id: 2, empire: 9 }).await;
    core.expect_silence().await;
}

#[tokio::test]
#[ignore = "needs MariaDB: run tools/test-db.sh"]
async fn renaming_checks_uniqueness_and_never_injects_sql() {
    let server = start_server_with_database().await;
    let mut core = core_peer(&server, 1, 30003).await;

    // Character 4 ("Nemo") takes a free name containing a raw latin1 byte (0xE9).
    let latin1_name = FixedCString::<25>::from_bytes(&[b'S', 0xE9, b'r', b'a']);
    core.send_packet(game_to_db::CHANGE_NAME, 3, &ChangeName { pid: 4, name: latin1_name }).await;
    let reply = core.receive().await;
    assert_eq!((reply.header, reply.handle), (db_to_game::CHANGE_NAME, 3));
    let confirmation = ChangeNameReply::decode(&mut &reply.payload[..]).unwrap();
    assert_eq!((confirmation.pid, confirmation.name.as_bytes()), (4, &[b'S', 0xE9, b'r', b'a'][..]));
    let stored: Vec<u8> = sqlx::query_scalar("SELECT name FROM player WHERE id = 4").fetch_one(&server.state.pools.player).await.unwrap();
    assert_eq!(stored, vec![b'S', 0xE9, b'r', b'a'], "latin1 bytes survive the round trip untouched");

    // A name already used by another character is refused.
    core.send_packet(game_to_db::CHANGE_NAME, 4, &ChangeName { pid: 4, name: FixedCString::from_text("sdfh") }).await;
    let refused = core.receive().await;
    assert_eq!((refused.header, refused.handle), (db_to_game::PLAYER_CREATE_ALREADY, 4));

    // SQL metacharacters are stored literally; the player table is still there afterwards.
    let hostile = "x'; DROP TABLE player;--";
    core.send_packet(game_to_db::CHANGE_NAME, 5, &ChangeName { pid: 4, name: FixedCString::from_text(hostile) }).await;
    assert_eq!(core.receive().await.header, db_to_game::CHANGE_NAME);
    let stored: Vec<u8> = sqlx::query_scalar("SELECT name FROM player WHERE id = 4").fetch_one(&server.state.pools.player).await.unwrap();
    assert_eq!(stored, hostile.as_bytes());
}

#[tokio::test]
#[ignore = "needs MariaDB: run tools/test-db.sh"]
async fn player_count_reports_are_recorded_per_core() {
    let server = start_server_with_database().await;
    let mut core = core_peer(&server, 1, 30003).await;
    core.send_packet(game_to_db::PLAYER_COUNT, 0, &PlayerCountPacket { count: 42 }).await;
    // No reply: wait until the sequential handler ran by sending another request.
    auth_login(&mut core, 2, "kaze", 8008).await;
    let peer = server.state.peers.newest_first().into_iter().next().expect("one peer connected");
    assert_eq!(peer.user_count(), 42);
}
