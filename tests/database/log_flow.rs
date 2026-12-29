//! The events of a core end up in the log database `hyn_log` (run with `tools/test-db.sh`).

mod common;

use std::time::Duration;

use hyunasf_management::session::{MINIMUM_KEY_LENGTH, ManagementKey};
use hyunasf_protocol::game_events::{ChatRecord, ChatRecordKind, EventCounterpart, EventItem, EventSubject, GameEvent, GameEventKind, LogRecord, headers};
use hyunasf_protocol::message_codec::MessageCodec;
use sqlx::{MySqlPool, Row};

use common::{TestPeer, game_core_setup, start_server_with_management};

fn key() -> ManagementKey {
    ManagementKey::from_text(&"k".repeat(MINIMUM_KEY_LENGTH)).unwrap()
}

fn subject(character_id: u32) -> EventSubject {
    EventSubject { account_id: 5, character_id, character_name: "Işıl".into(), character_level: 30, ip_address: "192.0.2.7".into(), map_index: 21, x: 1_000, y: -2 }
}

fn event(happened_at_ms: i64, kind: GameEventKind, subject: EventSubject) -> GameEvent {
    GameEvent { happened_at_ms, kind, operation_id: None, subject, item: None, gold_change: None, cheque_change: None, counterpart: None, counterpart_vnum: None, detail: None }
}

async fn wait_for_rows(pool: &MySqlPool, table: &str, character_id: u32, count: i64) {
    for _ in 0..100 {
        let found: i64 = sqlx::query_scalar(&format!("SELECT COUNT(*) FROM {table} WHERE character_id=?")).bind(character_id).fetch_one(pool).await.unwrap();
        if found == count {
            return;
        }
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    panic!("{table} never had {count} rows of character {character_id}");
}

#[tokio::test]
#[ignore = "needs MariaDB: run tools/test-db.sh"]
async fn events_and_chat_are_stored_with_their_core_and_without_zeroes() {
    let (server, _, pool) = start_server_with_management(&key()).await;
    let mut core = TestPeer::connect(&server).await;
    core.send_setup(&game_core_setup(3, 30901)).await;
    core.receive().await;
    core.send(headers::GAME_TO_DB_CORE_NAME, "srv1-ch3-core1".to_string().to_message_bytes()).await;

    let character_id = 960_001;
    // 2026-12-24 21:00:00.123 UTC.
    let login = event(1_798_146_000_123, GameEventKind::Login, subject(character_id));
    let bought = GameEvent { item: Some(EventItem { id: Some(4_000_000_000), vnum: 27001, count: 5 }), gold_change: Some(-500), counterpart_vnum: Some(9003), ..event(1_798_146_001_000, GameEventKind::NpcShopBuy, subject(character_id)) };
    // The database has no such year: this row is refused, its neighbours are kept.
    let nonsense = event(i64::MAX, GameEventKind::LevelUp, subject(character_id));
    let gone = event(1_798_146_002_000, GameEventKind::ItemDestroy, EventSubject { character_id, ..EventSubject::default() });
    let visited = GameEvent { operation_id: Some(u64::from(u32::MAX) + 7), counterpart: Some(EventCounterpart { character_id: 960_002, name: "Ayşe".into() }), ..event(1_798_146_002_500, GameEventKind::GmCommand, subject(character_id)) };
    let said = ChatRecord { happened_at_ms: 1_798_146_003_000, kind: ChatRecordKind::Talk, subject: subject(character_id), message: "günaydın 'dostlar'; -- ş".into() };
    let mut records: Vec<LogRecord> = [login, nonsense, bought, gone, visited].into_iter().map(|event| LogRecord::Event { event }).collect();
    records.push(LogRecord::Chat { chat: said });
    core.send(headers::GAME_TO_DB_LOG, records.to_message_bytes()).await;

    wait_for_rows(&pool, "game_event", character_id, 4).await;
    wait_for_rows(&pool, "chat_message", character_id, 1).await;
    assert_eq!(server.state.game_log.lost_rows(), 1);

    let columns = "CAST(event_date AS CHAR), CONVERT(event_type USING utf8mb4), account_id, character_name, CAST(channel AS SIGNED), core_name, position_y, item_id, gold_change, counterpart_vnum, detail, counterpart_character_id, counterpart_name, operation_id";
    let rows = sqlx::query(&format!("SELECT {columns} FROM game_event WHERE character_id=? ORDER BY event_date")).bind(character_id).fetch_all(&pool).await.unwrap();
    let first = &rows[0];
    assert_eq!((first.get::<String, _>(0).as_str(), first.get::<String, _>(1).as_str()), ("2026-12-24 21:00:00.123", "LOGIN"));
    assert_eq!((first.get::<Option<u64>, _>(2), first.get::<Option<String>, _>(3).as_deref()), (Some(5), Some("Işıl")));
    assert_eq!((first.get::<Option<i64>, _>(4), first.get::<Option<String>, _>(5).as_deref(), first.get::<Option<i32>, _>(6)), (Some(3), Some("srv1-ch3-core1"), Some(-2)));
    assert_eq!((first.get::<Option<u64>, _>(7), first.get::<Option<i64>, _>(8), first.get::<Option<String>, _>(10)), (None, None, None));
    let second = &rows[1];
    assert_eq!((second.get::<Option<u64>, _>(7), second.get::<Option<i64>, _>(8), second.get::<Option<u32>, _>(9)), (Some(4_000_000_000), Some(-500), Some(9003)));
    let third = &rows[2];
    assert_eq!((third.get::<Option<u64>, _>(2), third.get::<Option<String>, _>(3)), (None, None), "none is NULL");
    assert_eq!((third.get::<Option<u64>, _>(11), third.get::<Option<String>, _>(12)), (None, None), "none is NULL");
    let fourth = &rows[3];
    assert_eq!((fourth.get::<Option<u64>, _>(11), fourth.get::<Option<String>, _>(12).as_deref()), (Some(960_002), Some("Ayşe")));
    assert_eq!((third.get::<Option<u64>, _>(13), fourth.get::<Option<u64>, _>(13)), (None, Some(u64::from(u32::MAX) + 7)));

    let message: String = sqlx::query_scalar("SELECT message FROM chat_message WHERE character_id=?").bind(character_id).fetch_one(&pool).await.unwrap();
    assert_eq!(message, "günaydın 'dostlar'; -- ş");
}

/// A server without `hyn_log` (or without the right to use it) is a database that is not ready, not a wrong row: the
/// rows wait for the installation.
#[tokio::test]
#[ignore = "needs MariaDB: run tools/test-db.sh"]
async fn a_log_database_that_is_not_installed_refuses_no_row() {
    use hyunasf_db_service::game_log::{LogRow, LogStore, LogStoreError, ManagementAction};
    let (server, _, _) = start_server_with_management(&key()).await;
    let missing = hyunasf_common::config::SqlEndpoint { database: "hyn_missing".into(), ..server.state.config.log_database.clone() };
    let row = LogRow::Management(ManagementAction { operator_name: "nobody".into(), action_type: "KICK", ..ManagementAction::default() });
    let result = hyunasf_db_service::repository::game_log::GameLogRepository::new(&missing).store(&[row]).await;
    assert!(matches!(result, Err(LogStoreError::Unavailable(_))), "{result:?}");
}
