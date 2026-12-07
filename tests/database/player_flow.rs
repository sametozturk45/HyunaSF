//! Character load/save, quests and affects against a real MariaDB (run with `tools/test-db.sh`).
//!
//! Every test creates its own account and character ids, so they can run in parallel.

mod common;

use hyunasf_protocol::db_frame::DbFrame;
use hyunasf_protocol::generated::common_packets::NeedLoginLogInfo;
use hyunasf_protocol::generated::constants::{INVENTORY, SAFEBOX};
use hyunasf_protocol::generated::game_to_db::{AddAffect, AuthLogin, LoginByKey, RemoveAffect};
use hyunasf_protocol::generated::common_packets::AffectElement;
use hyunasf_protocol::generated::headers::{db_to_game, game_to_db};
use hyunasf_protocol::generated::tables::{AccountTable, LogoutPacket, PlayerItem, PlayerLoadPacket, PlayerTable, QuestTable};
use hyunasf_protocol::wire::{FixedCString, WireCodec};
use sqlx::Row;

use common::{TestPeer, TestServer, game_core_setup, start_server_with_database};

const CLIENT_KEY: [u32; 4] = [5, 6, 7, 8];

/// Ids that belong to one test.
#[derive(Clone, Copy)]
struct Fixture {
    account_id: u32,
    player_id: u32,
}

impl Fixture {
    fn login_name(&self) -> String {
        format!("pf{}", self.account_id)
    }
}

async fn execute(server: &TestServer, statement: &str, binds: &[u32]) {
    let mut query = sqlx::query(statement);
    for value in binds {
        query = query.bind(*value);
    }
    query.execute(&server.state.pools.player).await.unwrap();
}

/// Creates the account's `player_index` row and one character, removing leftovers of earlier runs.
async fn seed(server: &TestServer, fixture: Fixture) {
    let pool = &server.state.pools.player;
    for table in ["item WHERE owner_id", "quest WHERE dwPID", "affect WHERE dwPID", "player WHERE id"] {
        execute(server, &format!("DELETE FROM {table}=?"), &[fixture.player_id]).await;
    }
    execute(server, "DELETE FROM player_index WHERE id=?", &[fixture.account_id]).await;
    execute(server, "INSERT INTO player_index (id, pid1, empire) VALUES(?, ?, 1)", &[fixture.account_id, fixture.player_id]).await;

    // Skill blob: raw bytes of `TPlayerSkill[255]` (3 + ... bytes each); only the levels matter here.
    let mut skills = PlayerTable::default().skills;
    skills[121].level = 7;
    skills[123].level = 9; // reset to 0 on load
    sqlx::query("INSERT INTO player (id, account_id, name, job, level, gold, x, y, st, skill_level) VALUES(?, ?, ?, 2, 30, 777, 1000, 2000, 11, ?)")
        .bind(fixture.player_id)
        .bind(fixture.account_id)
        .bind(format!("Pf{}", fixture.player_id))
        .bind(skills.to_wire_bytes())
        .execute(pool)
        .await
        .unwrap();
}

async fn core_peer(server: &TestServer, port: u16) -> TestPeer {
    let mut core = TestPeer::connect(server).await;
    core.send_setup(&game_core_setup(1, port)).await;
    core.receive().await; // DG_MAP_LOCATIONS
    core
}

/// AUTH_LOGIN + LOGIN_BY_KEY: afterwards the account has a login record the player load can use.
async fn log_in(core: &mut TestPeer, fixture: Fixture, login_key: u32) -> AccountTable {
    let request = AuthLogin {
        id: fixture.account_id,
        login_key,
        login: FixedCString::from_text(&fixture.login_name()),
        client_key: CLIENT_KEY,
        ..AuthLogin::default()
    };
    core.send_packet(game_to_db::AUTH_LOGIN, 1, &request).await;
    core.receive().await;
    let by_key = LoginByKey { login: FixedCString::from_text(&fixture.login_name()), login_key, client_key: CLIENT_KEY, ip: FixedCString::from_text("203.0.113.9") };
    core.send_packet(game_to_db::LOGIN_BY_KEY, 2, &by_key).await;
    let reply = core.receive().await;
    assert_eq!(reply.header, db_to_game::LOGIN_SUCCESS);
    AccountTable::decode(&mut &reply.payload[..]).unwrap()
}

async fn log_out(core: &mut TestPeer, fixture: Fixture) {
    let logout = LogoutPacket { login: FixedCString::from_text(&fixture.login_name()), ..LogoutPacket::default() };
    core.send_packet(game_to_db::LOGOUT, 0, &logout).await;
}

async fn request_load(core: &mut TestPeer, fixture: Fixture, handle: u32) {
    core.send_packet(game_to_db::PLAYER_LOAD, handle, &PlayerLoadPacket { account_id: fixture.account_id, player_id: fixture.player_id, account_index: 0 }).await;
}

/// The full successful load answer, decoded.
struct LoadedCharacter {
    player: PlayerTable,
    login_log: Option<NeedLoginLogInfo>,
    items: Vec<PlayerItem>,
    quests: Vec<QuestTable>,
    affects: Vec<AffectElement>,
    affect_owner: u32,
}

fn decode_counted<T: WireCodec>(frame: &DbFrame, skip: usize) -> Vec<T> {
    let mut payload = &frame.payload[skip..];
    let count = u32::decode(&mut payload).unwrap() as usize;
    assert_eq!(payload.len(), count * T::WIRE_SIZE, "payload length must match the count");
    (0..count).map(|_| T::decode(&mut payload).unwrap()).collect()
}

async fn receive_loaded_character(core: &mut TestPeer, handle: u32) -> LoadedCharacter {
    let success = core.receive().await;
    assert_eq!((success.header, success.handle), (db_to_game::PLAYER_LOAD_SUCCESS, handle));
    let player = PlayerTable::decode(&mut &success.payload[..]).unwrap();

    let mut next = core.receive().await;
    let login_log = (next.header == db_to_game::NEED_LOGIN_LOG).then(|| NeedLoginLogInfo::decode(&mut &next.payload[..]).unwrap());
    if login_log.is_some() {
        next = core.receive().await;
    }
    assert_eq!(next.header, db_to_game::ITEM_LOAD);
    let items = decode_counted(&next, 0);
    let quest_frame = core.receive().await;
    assert_eq!(quest_frame.header, db_to_game::QUEST_LOAD);
    let quests = decode_counted(&quest_frame, 0);
    let affect_frame = core.receive().await;
    assert_eq!(affect_frame.header, db_to_game::AFFECT_LOAD);
    let affect_owner = u32::decode(&mut &affect_frame.payload[..]).unwrap();
    let affects = decode_counted(&affect_frame, 4);
    LoadedCharacter { player, login_log, items, quests, affects, affect_owner }
}

fn inventory_item(id: u32, owner: u32, window: u32) -> PlayerItem {
    PlayerItem { id, owner, window: window as u8, pos: 3, count: 2, vnum: 27001, ..PlayerItem::default() }
}

#[tokio::test]
#[ignore = "needs MariaDB: run tools/test-db.sh"]
async fn load_from_sql_sends_character_items_quests_and_affects() {
    let server = start_server_with_database().await;
    let fixture = Fixture { account_id: 910, player_id: 910_001 };
    seed(&server, fixture).await;
    let (inventory_id, safebox_id) = (910_501, 910_502);
    for (item_id, window) in [(inventory_id, INVENTORY), (safebox_id, SAFEBOX)] {
        server.state.items.save(&inventory_item(item_id, fixture.player_id, window)).await.unwrap();
    }
    for quest in [("quest_a", "state", 3), ("quest_b", "zero", 0)] {
        let value = QuestTable { pid: fixture.player_id, name: FixedCString::from_text(quest.0), state: FixedCString::from_text(quest.1), value: quest.2 };
        sqlx::query("INSERT INTO quest (dwPID, szName, szState, lValue) VALUES(?, ?, ?, ?)")
            .bind(value.pid)
            .bind(quest.0)
            .bind(quest.1)
            .bind(value.value)
            .execute(&server.state.pools.player)
            .await
            .unwrap();
    }
    sqlx::query("INSERT INTO affect (dwPID, bType, bApplyOn, lApplyValue, dwFlag, lDuration, lSPCost) VALUES(?, 5, 2, 10, 4, 600, 3)")
        .bind(fixture.player_id)
        .execute(&server.state.pools.player)
        .await
        .unwrap();

    let mut core = core_peer(&server, 30101).await;
    log_in(&mut core, fixture, 9101).await;
    request_load(&mut core, fixture, 5).await;
    let loaded = receive_loaded_character(&mut core, 5).await;

    assert_eq!(loaded.player.id, fixture.player_id);
    assert_eq!(loaded.player.name.to_text_lossy(), format!("Pf{}", fixture.player_id));
    assert_eq!((loaded.player.job, loaded.player.level, loaded.player.gold, loaded.player.x, loaded.player.y, loaded.player.st), (2, 30, 777, 1000, 2000, 11));
    assert_eq!(loaded.player.skills[121].level, 7);
    assert_eq!(loaded.player.skills[123].level, 0, "SKILL_CREATE is reset on load");
    assert_eq!(loaded.player.sub_skill_point, (30 - 9) - 7);
    assert_eq!(loaded.login_log, Some(NeedLoginLogInfo { player_id: fixture.player_id }));

    assert_eq!(loaded.items.len(), 1, "safebox items are not part of the character load");
    assert_eq!((loaded.items[0].id, loaded.items[0].owner, loaded.items[0].window), (inventory_id, fixture.player_id, INVENTORY as u8));
    assert_eq!(loaded.quests.len(), 2, "the database path returns zero-valued quests too");
    assert_eq!(loaded.affect_owner, fixture.player_id);
    assert_eq!((loaded.affects[0].kind, loaded.affects[0].duration), (5, 600));

    // Loading registered the item cache set; the player row itself is cached only by a later save.
    assert!(server.state.cache.has_owner_set(fixture.player_id));
    assert!(server.state.cache.get_item(inventory_id).is_some());

    // The account is now playing: a second load is refused.
    request_load(&mut core, fixture, 6).await;
    let refused = core.receive().await;
    assert_eq!((refused.header, refused.handle, refused.payload.len()), (db_to_game::PLAYER_LOAD_FAILED, 6, 0));
}

#[tokio::test]
#[ignore = "needs MariaDB: run tools/test-db.sh"]
async fn saved_changes_are_served_from_the_cache_and_flushed_to_sql() {
    let server = start_server_with_database().await;
    let fixture = Fixture { account_id: 911, player_id: 911_001 };
    seed(&server, fixture).await;
    let mut core = core_peer(&server, 30102).await;
    log_in(&mut core, fixture, 9111).await;

    request_load(&mut core, fixture, 1).await;
    let mut character = receive_loaded_character(&mut core, 1).await.player;

    // The game core saves changes: they only reach the cache.
    character.gold = 5;
    character.x = 9;
    character.skills[124].level = 4;
    core.send_packet(game_to_db::PLAYER_SAVE, 0, &character).await;
    let new_item = inventory_item(911_501, fixture.player_id, INVENTORY);
    core.send_packet(game_to_db::ITEM_SAVE, 0, &new_item).await;

    log_out(&mut core, fixture).await;
    let account = log_in(&mut core, fixture, 9112).await;
    assert_eq!(account.players[0].x, 9, "the character list shows the cached state");

    request_load(&mut core, fixture, 2).await;
    let cached = receive_loaded_character(&mut core, 2).await;
    assert_eq!((cached.player.gold, cached.player.x, cached.player.skills[124].level), (5, 9, 4));
    assert!(cached.player.logoff_interval < 5);
    assert_eq!(cached.items.len(), 1, "items come from the cache set");
    assert_eq!(cached.items[0].id, 911_501);
    // The re-login created a fresh login record, so the core is asked for a login log entry again.
    assert_eq!(cached.login_log, Some(NeedLoginLogInfo { player_id: fixture.player_id }));

    let gold_in_sql = || async {
        sqlx::query("SELECT CAST(gold AS SIGNED) FROM player WHERE id=?")
            .bind(fixture.player_id)
            .fetch_one(&server.state.pools.player)
            .await
            .unwrap()
            .get::<i64, _>(0)
    };
    assert_eq!(gold_in_sql().await, 777, "write-behind: SQL still has the old value");
    server.state.cache.flush_player(fixture.player_id).await;
    assert_eq!(gold_in_sql().await, 5);

    // A fresh server state (empty cache) now reads the flushed values from SQL.
    let loaded_again = state_player_from_sql(&server, fixture).await;
    assert_eq!((loaded_again.gold, loaded_again.x, loaded_again.skills[124].level), (5, 9, 4));
}

async fn state_player_from_sql(server: &TestServer, fixture: Fixture) -> PlayerTable {
    server.state.players.load(fixture.player_id).await.unwrap().expect("character exists")
}

#[tokio::test]
#[ignore = "needs MariaDB: run tools/test-db.sh"]
async fn unknown_character_and_missing_login_fail_the_load() {
    let server = start_server_with_database().await;
    let fixture = Fixture { account_id: 912, player_id: 912_001 };
    seed(&server, fixture).await;
    let mut core = core_peer(&server, 30103).await;

    // No login record for the account yet.
    request_load(&mut core, fixture, 1).await;
    assert_eq!(core.receive().await.header, db_to_game::PLAYER_LOAD_FAILED);

    log_in(&mut core, fixture, 9121).await;
    request_load(&mut core, Fixture { player_id: 912_999, ..fixture }, 2).await;
    let reply = core.receive().await;
    assert_eq!((reply.header, reply.handle), (db_to_game::PLAYER_LOAD_FAILED, 2));
    assert!(!server.state.cache.has_owner_set(912_999), "a failed load leaves no cache state behind");

    // The failed attempts did not consume the "playing" state.
    request_load(&mut core, fixture, 3).await;
    assert_eq!(core.receive().await.header, db_to_game::PLAYER_LOAD_SUCCESS);
}

#[tokio::test]
#[ignore = "needs MariaDB: run tools/test-db.sh"]
async fn quests_and_affects_are_written_through_to_sql() {
    let server = start_server_with_database().await;
    let fixture = Fixture { account_id: 913, player_id: 913_001 };
    seed(&server, fixture).await;
    let mut core = core_peer(&server, 30104).await;
    let pid = fixture.player_id;

    // Quest save: non-zero replaces, zero deletes.
    let quest = |name: &str, value: i32| QuestTable { pid, name: FixedCString::from_text(name), state: FixedCString::from_text("run"), value };
    let mut payload = Vec::new();
    for entry in [quest("keep", 4), quest("gone", 1)] {
        payload.extend(entry.to_wire_bytes());
    }
    core.send(game_to_db::QUEST_SAVE, payload).await;
    core.send(game_to_db::QUEST_SAVE, quest("gone", 0).to_wire_bytes()).await;

    let element = AffectElement { kind: 7, apply_on: 1, apply_value: -3, flag: 2, duration: 120, sp_cost: 1 };
    core.send_packet(game_to_db::ADD_AFFECT, 0, &AddAffect { pid, elem: element.clone() }).await;
    core.send_packet(game_to_db::ADD_AFFECT, 0, &AddAffect { pid, elem: AffectElement { kind: 8, ..element.clone() } }).await;
    core.send_packet(game_to_db::REMOVE_AFFECT, 0, &RemoveAffect { pid, kind: 8, apply_on: 1 }).await;

    // Frames of one peer are processed in order; a final request proves the previous ones finished.
    log_in(&mut core, fixture, 9131).await;

    let quests = sqlx::query("SELECT szName, CAST(lValue AS SIGNED) FROM quest WHERE dwPID=?").bind(pid).fetch_all(&server.state.pools.player).await.unwrap();
    assert_eq!(quests.len(), 1);
    assert_eq!(quests[0].get::<i64, _>(1), 4);
    let affects = sqlx::query("SELECT CAST(bType AS SIGNED), CAST(lApplyValue AS SIGNED), CAST(lDuration AS SIGNED) FROM affect WHERE dwPID=?")
        .bind(pid)
        .fetch_all(&server.state.pools.player)
        .await
        .unwrap();
    assert_eq!(affects.len(), 1);
    assert_eq!((affects[0].get::<i64, _>(0), affects[0].get::<i64, _>(1), affects[0].get::<i64, _>(2)), (7, -3, 120));
}
