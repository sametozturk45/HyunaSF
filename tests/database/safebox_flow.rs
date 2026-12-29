//! Safebox and mall packets against a real MariaDB (run with `tools/test-db.sh`).

mod common;

use hyunasf_db_service::handlers::safebox::protect_readable_passwords;
use hyunasf_protocol::generated::headers::{db_to_game, game_to_db};
use hyunasf_protocol::generated::tables::{PlayerItem, SafeboxChangePasswordPacket, SafeboxChangeSizePacket, SafeboxLoadPacket, SafeboxTable};
use hyunasf_protocol::wire::{FixedCString, WireCodec};

use common::{TestPeer, game_core_setup, start_server_with_database};

const ACCOUNT_ID: u32 = 940_001;

fn load_request(password: &str) -> SafeboxLoadPacket {
    SafeboxLoadPacket { id: ACCOUNT_ID, login: FixedCString::from_text("safebox_tester"), password: FixedCString::from_text(password) }
}

fn change_password(old: &str, new: &str) -> SafeboxChangePasswordPacket {
    SafeboxChangePasswordPacket { id: ACCOUNT_ID, old_password: FixedCString::from_text(old), new_password: FixedCString::from_text(new) }
}

/// Splits a load answer into its header and items.
fn decode_load(payload: &[u8]) -> (SafeboxTable, Vec<PlayerItem>) {
    let mut input = payload;
    let table = SafeboxTable::decode(&mut input).unwrap();
    let items = (0..table.item_count).map(|_| PlayerItem::decode(&mut input).unwrap()).collect();
    (table, items)
}

async fn stored_password(pool: &sqlx::MySqlPool) -> String {
    sqlx::query_scalar("SELECT password FROM safebox WHERE account_id = ?").bind(ACCOUNT_ID).fetch_one(pool).await.unwrap()
}

#[tokio::test]
#[ignore = "needs MariaDB: run tools/test-db.sh"]
async fn safebox_and_mall_load_resize_and_change_password() {
    let server = start_server_with_database().await;
    let pool = server.state.pools.player.clone();
    sqlx::query("DELETE FROM safebox WHERE account_id = ?").bind(ACCOUNT_ID).execute(&pool).await.unwrap();
    sqlx::query("DELETE FROM item WHERE owner_id = ? AND `window` IN ('SAFEBOX','MALL')").bind(ACCOUNT_ID).execute(&pool).await.unwrap();
    for (id, window, pos, vnum) in [(940_101u32, "SAFEBOX", 3u32, 27001u32), (940_102, "MALL", 5, 27002)] {
        sqlx::query("INSERT INTO item (id, owner_id, `window`, pos, count, vnum) VALUES (?, ?, ?, ?, 1, ?)")
            .bind(id).bind(ACCOUNT_ID).bind(window).bind(pos).bind(vnum).execute(&pool).await.unwrap();
    }

    let mut core = TestPeer::connect(&server).await;
    core.send_setup(&game_core_setup(1, 30321)).await;
    core.receive().await; // DG_MAP_LOCATIONS

    // No row yet: only the default password opens it, and it comes back empty-sized with the account's items.
    core.send_packet(game_to_db::SAFEBOX_LOAD, 7, &load_request("123456")).await;
    let frame = core.receive().await;
    assert_eq!((frame.header, frame.handle, frame.payload.len()), (db_to_game::SAFEBOX_WRONG_PASSWORD, 7, 0));

    core.send_packet(game_to_db::SAFEBOX_LOAD, 8, &load_request("000000")).await;
    let frame = core.receive().await;
    assert_eq!((frame.header, frame.handle), (db_to_game::SAFEBOX_LOAD, 8));
    let (table, items) = decode_load(&frame.payload);
    assert_eq!((table.id, table.size, table.gold, items.len()), (ACCOUNT_ID, 0, 0, 1));
    assert_eq!((items[0].id, items[0].pos, items[0].vnum), (940_101, 3, 27001));

    // First purchase inserts the row; growing it updates it. Both answer with the new size.
    core.send_packet(game_to_db::SAFEBOX_CHANGE_SIZE, 9, &SafeboxChangeSizePacket { id: ACCOUNT_ID, size: 1 }).await;
    let frame = core.receive().await;
    assert_eq!((frame.header, frame.handle, &frame.payload[..]), (db_to_game::SAFEBOX_CHANGE_SIZE, 9, &[1u8][..]));
    core.send_packet(game_to_db::SAFEBOX_CHANGE_SIZE, 9, &SafeboxChangeSizePacket { id: ACCOUNT_ID, size: 3 }).await;
    assert_eq!(&core.receive().await.payload[..], &[3u8]);

    // The mall always reports size 1 and serves only its own window.
    core.send_packet(game_to_db::MALL_LOAD, 10, &load_request("000000")).await;
    let frame = core.receive().await;
    assert_eq!(frame.header, db_to_game::MALL_LOAD);
    let (table, items) = decode_load(&frame.payload);
    assert_eq!((table.size, items.len(), items[0].vnum), (1, 1, 27002));

    // Password change: wrong old password is refused, the default one is accepted on an unset password.
    core.send_packet(game_to_db::SAFEBOX_CHANGE_PASSWORD, 11, &change_password("999999", "abc123")).await;
    assert_eq!(&core.receive().await.payload[..], &[0u8]);
    core.send_packet(game_to_db::SAFEBOX_CHANGE_PASSWORD, 11, &change_password("000000", "abc123")).await;
    let frame = core.receive().await;
    assert_eq!((frame.header, &frame.payload[..]), (db_to_game::SAFEBOX_CHANGE_PASSWORD_ANSWER, &[1u8][..]));

    // The old default no longer opens it; the new password does (case sensitive on load).
    core.send_packet(game_to_db::SAFEBOX_LOAD, 12, &load_request("000000")).await;
    assert_eq!(core.receive().await.header, db_to_game::SAFEBOX_WRONG_PASSWORD);
    core.send_packet(game_to_db::SAFEBOX_LOAD, 12, &load_request("ABC123")).await;
    assert_eq!(core.receive().await.header, db_to_game::SAFEBOX_WRONG_PASSWORD);
    core.send_packet(game_to_db::SAFEBOX_LOAD, 12, &load_request("abc123")).await;
    let (table, _) = decode_load(&core.receive().await.payload);
    assert_eq!(table.size, 3);

    // Only a hash is stored, and the old password must be typed exactly (the original ignored the case here).
    let stored = stored_password(&pool).await;
    assert!(stored.starts_with("pbkdf2-sha256$") && !stored.contains("abc123"), "{stored}");
    core.send_packet(game_to_db::SAFEBOX_CHANGE_PASSWORD, 13, &change_password("ABC123", "zzz999")).await;
    assert_eq!(&core.receive().await.payload[..], &[0u8]);
    assert_eq!(stored_password(&pool).await, stored);
    core.send_packet(game_to_db::SAFEBOX_CHANGE_PASSWORD, 13, &change_password("abc123", "zzz999")).await;
    assert_eq!(&core.receive().await.payload[..], &[1u8]);

    // A password stored readable, as the original did, becomes a hash when the service starts and still opens.
    sqlx::query("UPDATE safebox SET password = 'old1' WHERE account_id = ?").bind(ACCOUNT_ID).execute(&pool).await.unwrap();
    assert!(protect_readable_passwords(&server.state).await.unwrap() >= 1);
    assert!(stored_password(&pool).await.starts_with("pbkdf2-sha256$"));
    assert_eq!(protect_readable_passwords(&server.state).await.unwrap(), 0, "hashes are left alone");
    core.send_packet(game_to_db::SAFEBOX_CHANGE_PASSWORD, 13, &change_password("old1", "zzz999")).await;
    assert_eq!(&core.receive().await.payload[..], &[1u8]);

    // Saving writes the gold (the original never reads it back, so check SQL directly).
    let save = SafeboxTable { id: ACCOUNT_ID, size: 3, gold: 12_345, item_count: 0 };
    core.send_packet(game_to_db::SAFEBOX_SAVE, 0, &save).await;
    core.send_packet(game_to_db::SAFEBOX_LOAD, 14, &load_request("zzz999")).await; // round trip: earlier frames are done
    core.receive().await;
    let gold: i64 = sqlx::query_scalar("SELECT CAST(gold AS SIGNED) FROM safebox WHERE account_id = ?").bind(ACCOUNT_ID).fetch_one(&pool).await.unwrap();
    assert_eq!(gold, 12_345);
}
