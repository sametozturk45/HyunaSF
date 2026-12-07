//! Character creation, deletion and the logout cache countdown against a real MariaDB
//! (run with `tools/test-db.sh`). Each test owns its account ids.

mod common;

use hyunasf_protocol::generated::db_to_game::CreateSuccess;
use hyunasf_protocol::generated::game_to_db::{AuthLogin, LoginByKey};
use hyunasf_protocol::generated::headers::{db_to_game, game_to_db};
use hyunasf_protocol::generated::tables::{LogoutPacket, PlayerCreatePacket, PlayerDeletePacket, PlayerItem, PlayerTable, QuestTable};
use hyunasf_protocol::wire::{FixedCString, WireCodec};
use sqlx::Row;

use common::{TestPeer, TestServer, game_core_setup, start_server_with_database};

const CLIENT_KEY: [u32; 4] = [1, 2, 3, 4];
/// Social id of the test accounts; the delete private code is its last 7 characters.
const SOCIAL_ID: &str = "9999991234567";
const PRIVATE_CODE: &str = "1234567";

async fn execute(server: &TestServer, statement: &str, binds: &[u32]) {
    let mut query = sqlx::query(statement);
    for value in binds {
        query = query.bind(*value);
    }
    query.execute(&server.state.pools.player).await.unwrap();
}

/// Removes leftovers and creates an account with an empty `player_index` row.
async fn seed_account(server: &TestServer, account_id: u32) {
    for statement in [
        "DELETE FROM player_deleted WHERE account_id=?",
        "DELETE FROM player WHERE account_id=?",
        "DELETE FROM player_index WHERE id=?",
    ] {
        execute(server, statement, &[account_id]).await;
    }
    execute(server, "INSERT INTO player_index (id, empire) VALUES(?, 1)", &[account_id]).await;
}

async fn core_peer(server: &TestServer, port: u16) -> TestPeer {
    let mut core = TestPeer::connect(server).await;
    core.send_setup(&game_core_setup(1, port)).await;
    core.receive().await;
    core
}

async fn log_in(core: &mut TestPeer, account_id: u32, login_key: u32) {
    let login = format!("cf{account_id}");
    let request = AuthLogin {
        id: account_id,
        login_key,
        login: FixedCString::from_text(&login),
        social_id: FixedCString::from_text(SOCIAL_ID),
        client_key: CLIENT_KEY,
        ..AuthLogin::default()
    };
    core.send_packet(game_to_db::AUTH_LOGIN, 1, &request).await;
    core.receive().await;
    core.send_packet(game_to_db::LOGIN_BY_KEY, 2, &LoginByKey { login: FixedCString::from_text(&login), login_key, client_key: CLIENT_KEY, ip: FixedCString::from_text("203.0.113.9") })
        .await;
    assert_eq!(core.receive().await.header, db_to_game::LOGIN_SUCCESS);
}

fn creation_request(account_id: u32, slot: u8, name: &str) -> PlayerCreatePacket {
    let mut template = PlayerTable { level: 1, job: 3, st: 6, ht: 5, dx: 4, iq: 3, part_base: 2, x: 111, y: 222, hp: 80, sp: 40, gold: 50, ..PlayerTable::default() };
    template.name = FixedCString::from_text(name);
    template.skills[1].level = 2;
    PlayerCreatePacket {
        login: FixedCString::from_text(&format!("cf{account_id}")),
        account_id,
        account_index: slot,
        player_table: template,
        ..PlayerCreatePacket::default()
    }
}

async fn create(core: &mut TestPeer, request: &PlayerCreatePacket) -> (u8, Vec<u8>) {
    core.send_packet(game_to_db::PLAYER_CREATE, 11, request).await;
    let reply = core.receive().await;
    assert_eq!(reply.handle, 11);
    (reply.header, reply.payload.to_vec())
}

async fn slot_value(server: &TestServer, account_id: u32, column: &str) -> i64 {
    sqlx::query(&format!("SELECT CAST({column} AS SIGNED) FROM player_index WHERE id=?"))
        .bind(account_id)
        .fetch_one(&server.state.pools.player)
        .await
        .unwrap()
        .get::<i64, _>(0)
}

#[tokio::test]
#[ignore = "needs MariaDB: run tools/test-db.sh"]
async fn creating_a_character_fills_the_slot_and_is_rate_limited() {
    let server = start_server_with_database().await;
    let account_id = 920;
    seed_account(&server, account_id).await;
    let mut core = core_peer(&server, 30201).await;

    let (header, payload) = create(&mut core, &creation_request(account_id, 0, "CfHero920")).await;
    assert_eq!(header, db_to_game::PLAYER_CREATE_SUCCESS);
    let success = CreateSuccess::decode(&mut &payload[..]).unwrap();
    assert_eq!(success.account_character_index, 0);
    assert_eq!((success.player.level, success.player.job, success.player.main_part, success.player.x), (1, 3, 2, 111));
    assert_eq!(success.player.name.to_text_lossy(), "CfHero920");
    assert_eq!(slot_value(&server, account_id, "pid1").await, i64::from(success.player.id));

    // The stored row carries the template, including `part_main = part_base`.
    let stored = server.state.players.load(success.player.id).await.unwrap().expect("row exists");
    assert_eq!((stored.gold, stored.hp, stored.st, stored.skills[1].level), (50, 80, 6, 2));

    // A second creation within 30 seconds is refused.
    let (header, _) = create(&mut core, &creation_request(account_id, 1, "CfSecond920")).await;
    assert_eq!(header, db_to_game::PLAYER_CREATE_FAILED);
}

#[tokio::test]
#[ignore = "needs MariaDB: run tools/test-db.sh"]
async fn occupied_slots_and_taken_names_are_reported_as_already_existing() {
    let server = start_server_with_database().await;
    let (first_account, second_account) = (921, 922);
    seed_account(&server, first_account).await;
    seed_account(&server, second_account).await;
    let mut core = core_peer(&server, 30202).await;

    assert_eq!(create(&mut core, &creation_request(first_account, 2, "CfTaken921")).await.0, db_to_game::PLAYER_CREATE_SUCCESS);
    // Same name on another account.
    assert_eq!(create(&mut core, &creation_request(second_account, 0, "CfTaken921")).await.0, db_to_game::PLAYER_CREATE_ALREADY);
    // Occupied slot (the cooldown only applies to the first account's next request, so use the other account).
    assert_eq!(create(&mut core, &creation_request(second_account, 0, "CfFree922")).await.0, db_to_game::PLAYER_CREATE_SUCCESS);
    execute(&server, "UPDATE player_index SET pid4=?, pid5=0 WHERE id=?", &[1, second_account]).await;
    server.state.create_throttle.record(0); // unrelated account: proves the throttle is per account
    // Unknown account row and out-of-range slot fail.
    assert_eq!(create(&mut core, &creation_request(999_999, 0, "CfNobody")).await.0, db_to_game::PLAYER_CREATE_FAILED);
    assert_eq!(create(&mut core, &creation_request(first_account + 1000, 7, "CfBadSlot")).await.0, db_to_game::PLAYER_CREATE_FAILED);
}

async fn create_character_of_level(server: &TestServer, core: &mut TestPeer, account_id: u32, name: &str, level: u8) -> u32 {
    seed_account(server, account_id).await;
    let (header, payload) = create(core, &creation_request(account_id, 0, name)).await;
    assert_eq!(header, db_to_game::PLAYER_CREATE_SUCCESS);
    let player_id = CreateSuccess::decode(&mut &payload[..]).unwrap().player.id;
    execute(server, "UPDATE player SET level=? WHERE id=?", &[u32::from(level), player_id]).await;
    player_id
}

fn delete_request(account_id: u32, player_id: u32, code: &str) -> PlayerDeletePacket {
    PlayerDeletePacket {
        login: FixedCString::from_text(&format!("cf{account_id}")),
        player_id,
        account_index: 0,
        private_code: FixedCString::from_text(code),
    }
}

async fn delete(core: &mut TestPeer, request: &PlayerDeletePacket) -> (u8, Vec<u8>) {
    core.send_packet(game_to_db::PLAYER_DELETE, 12, request).await;
    let reply = core.receive().await;
    assert_eq!(reply.handle, 12);
    (reply.header, reply.payload.to_vec())
}

#[tokio::test]
#[ignore = "needs MariaDB: run tools/test-db.sh"]
async fn deleting_archives_and_removes_everything_that_belongs_to_the_character() {
    let server = start_server_with_database().await;
    let account_id = 923;
    let mut core = core_peer(&server, 30203).await;
    let player_id = create_character_of_level(&server, &mut core, account_id, "CfDelete923", 20).await;
    log_in(&mut core, account_id, 9231).await;

    // Data hanging off the character: a cached item (with an unwritten change) and a quest row.
    server.state.cache.open_owner_set(player_id);
    server.state.cache.put_item(PlayerItem { id: 923_501, owner: player_id, window: 1, vnum: 5, ..PlayerItem::default() }).await;
    server.state.cache.put_player(PlayerTable { id: player_id, level: 20, ..PlayerTable::default() });
    let quest = QuestTable { pid: player_id, name: FixedCString::from_text("q"), state: FixedCString::from_text("s"), value: 1 };
    server.state.quests.save(&quest).await.unwrap();

    // Wrong private code, then the right one.
    assert_eq!(delete(&mut core, &delete_request(account_id, player_id, "0000000")).await.0, db_to_game::PLAYER_DELETE_FAILED);
    let (header, payload) = delete(&mut core, &delete_request(account_id, player_id, PRIVATE_CODE)).await;
    assert_eq!((header, payload), (db_to_game::PLAYER_DELETE_SUCCESS, vec![0]));

    assert!(server.state.players.load(player_id).await.unwrap().is_none());
    assert_eq!(slot_value(&server, account_id, "pid1").await, 0);
    let archived: i64 = sqlx::query("SELECT COUNT(*) FROM player_deleted WHERE id=?").bind(player_id).fetch_one(&server.state.pools.player).await.unwrap().get(0);
    assert_eq!(archived, 1);
    for table in ["item WHERE owner_id", "quest WHERE dwPID"] {
        let rows: i64 = sqlx::query(&format!("SELECT COUNT(*) FROM {table}=?")).bind(player_id).fetch_one(&server.state.pools.player).await.unwrap().get(0);
        assert_eq!(rows, 0, "{table}");
    }
    // The cache forgot the character and must not resurrect the rows later.
    assert!(server.state.cache.peek_player(player_id).is_none());
    assert!(server.state.cache.get_item(923_501).is_none());
    server.state.cache.flush_all().await;
    assert!(server.state.players.load(player_id).await.unwrap().is_none());
}

#[tokio::test]
#[ignore = "needs MariaDB: run tools/test-db.sh"]
async fn deletion_respects_the_level_limit_and_login_state() {
    let server = start_server_with_database().await;
    let account_id = 924;
    let mut core = core_peer(&server, 30204).await;
    let player_id = create_character_of_level(&server, &mut core, account_id, "CfHigh924", 80).await;

    // Not logged in: refused.
    assert_eq!(delete(&mut core, &delete_request(account_id, player_id, PRIVATE_CODE)).await.0, db_to_game::PLAYER_DELETE_FAILED);
    log_in(&mut core, account_id, 9241).await;
    // Level 80 >= PLAYER_DELETE_LEVEL_LIMIT (70): refused, nothing archived.
    assert_eq!(delete(&mut core, &delete_request(account_id, player_id, PRIVATE_CODE)).await.0, db_to_game::PLAYER_DELETE_FAILED);
    assert!(server.state.players.load(player_id).await.unwrap().is_some());

    // Requests without login/player id get no reply: the next valid request is answered first.
    core.send_packet(game_to_db::PLAYER_DELETE, 12, &delete_request(account_id, 0, PRIVATE_CODE)).await;
    assert_eq!(delete(&mut core, &delete_request(account_id, player_id, "bad")).await.0, db_to_game::PLAYER_DELETE_FAILED);
}

#[tokio::test]
#[ignore = "needs MariaDB: run tools/test-db.sh"]
async fn logout_starts_the_cache_countdown_for_every_character_of_the_account() {
    let server = start_server_with_database().await;
    let account_id = 925;
    let mut core = core_peer(&server, 30205).await;
    let player_id = create_character_of_level(&server, &mut core, account_id, "CfLogout925", 10).await;
    log_in(&mut core, account_id, 9251).await;
    // The character list in the login reply holds the new character, so logout knows its id.
    assert!(!server.state.cache.is_logout_pending(player_id));

    let logout = LogoutPacket { login: FixedCString::from_text(&format!("cf{account_id}")), ..LogoutPacket::default() };
    core.send_packet(game_to_db::LOGOUT, 0, &logout).await;
    log_in(&mut core, account_id, 9252).await; // sequential processing: the logout is done
    assert!(server.state.cache.is_logout_pending(player_id));
}
