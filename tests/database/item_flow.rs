//! Item save/destroy/flush packets against a real MariaDB (run with `tools/test-db.sh`).
//! Each test uses its own item id range so they can run in parallel.

mod common;

use std::time::Duration;

use hyunasf_protocol::generated::constants::{INVENTORY, SAFEBOX};
use hyunasf_protocol::generated::headers::game_to_db;
use hyunasf_protocol::generated::tables::{PlayerItem, PlayerItemAttribute};
use sqlx::Row;

use common::{TestPeer, TestServer, start_server_with_database};

fn item(id: u32, window: u32, owner: u32) -> PlayerItem {
    let mut item = PlayerItem { id, owner, window: window as u8, pos: 5, count: 3, vnum: 19, look: 77, ..PlayerItem::default() };
    item.sockets[0] = 1234;
    item.sockets[5] = -9; // signed extended socket
    item.attr[2] = PlayerItemAttribute { kind: 7, value: -12 };
    item
}

/// Row of `item`, or None.
async fn row(server: &TestServer, id: u32) -> Option<(u32, u32, u32, i32, i32, i16, u32)> {
    let row = sqlx::query("SELECT owner_id, `window`+0 AS window_index, vnum, socket0, socket5, attrvalue2, look FROM item WHERE id=?")
        .bind(id)
        .fetch_optional(&server.state.pools.player)
        .await
        .unwrap()?;
    Some((
        row.get::<u32, _>("owner_id"),
        row.get::<i64, _>("window_index") as u32,
        row.get::<u32, _>("vnum"),
        row.get::<u32, _>("socket0") as i32,
        row.get::<i32, _>("socket5"),
        row.get::<i16, _>("attrvalue2"),
        row.get::<i32, _>("look") as u32,
    ))
}

/// Handlers have no reply, so wait until the row reaches the expected state.
async fn wait_for_row(server: &TestServer, id: u32, present: bool) -> Option<(u32, u32, u32, i32, i32, i16, u32)> {
    for _ in 0..50 {
        let current = row(server, id).await;
        if current.is_some() == present {
            return current;
        }
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    panic!("item {id} did not become present={present}");
}

async fn cleanup(server: &TestServer, id: u32) {
    sqlx::query("DELETE FROM item WHERE id=?").bind(id).execute(&server.state.pools.player).await.unwrap();
}

#[tokio::test]
#[ignore = "needs MariaDB: run tools/test-db.sh"]
async fn safebox_items_are_written_straight_to_sql() {
    let server = start_server_with_database().await;
    let mut peer = TestPeer::connect(&server).await;
    let id = 900_000_001;
    cleanup(&server, id).await;

    peer.send_packet(game_to_db::ITEM_SAVE, 0, &item(id, SAFEBOX, 50)).await;
    let stored = wait_for_row(&server, id, true).await.unwrap();
    assert_eq!(stored, (50, SAFEBOX, 19, 1234, -9, -12, 77));
    cleanup(&server, id).await;
}

#[tokio::test]
#[ignore = "needs MariaDB: run tools/test-db.sh"]
async fn inventory_items_wait_in_the_cache_until_flushed() {
    let server = start_server_with_database().await;
    let mut peer = TestPeer::connect(&server).await;
    let id = 900_000_010;
    cleanup(&server, id).await;
    server.state.cache.open_owner_set(60);

    peer.send_packet(game_to_db::ITEM_SAVE, 0, &item(id, INVENTORY, 60)).await;
    tokio::time::sleep(Duration::from_millis(300)).await;
    assert!(row(&server, id).await.is_none(), "write-behind: nothing in SQL yet");
    assert!(server.state.cache.get_item(id).is_some());

    peer.send(game_to_db::ITEM_FLUSH, id.to_le_bytes().to_vec()).await;
    let stored = wait_for_row(&server, id, true).await.unwrap();
    assert_eq!(stored.0, 60);

    // Destroy deletes the row and forgets the cached copy.
    let mut payload = id.to_le_bytes().to_vec();
    payload.extend_from_slice(&60u32.to_le_bytes());
    peer.send(game_to_db::ITEM_DESTROY, payload).await;
    wait_for_row(&server, id, false).await;
    assert!(server.state.cache.get_item(id).is_none());
}

#[tokio::test]
#[ignore = "needs MariaDB: run tools/test-db.sh"]
async fn item_of_an_uncached_owner_is_written_immediately() {
    let server = start_server_with_database().await;
    let mut peer = TestPeer::connect(&server).await;
    let id = 900_000_020;
    cleanup(&server, id).await;

    peer.send_packet(game_to_db::ITEM_SAVE, 0, &item(id, INVENTORY, 61)).await;
    wait_for_row(&server, id, true).await;
    assert!(server.state.cache.get_item(id).is_none(), "not kept in RAM without an owner set");
    cleanup(&server, id).await;
}

#[tokio::test]
#[ignore = "needs MariaDB: run tools/test-db.sh"]
async fn shutdown_flush_persists_cached_items() {
    let server = start_server_with_database().await;
    let mut peer = TestPeer::connect(&server).await;
    let id = 900_000_030;
    cleanup(&server, id).await;
    server.state.cache.open_owner_set(62);
    peer.send_packet(game_to_db::ITEM_SAVE, 0, &item(id, INVENTORY, 62)).await;
    tokio::time::sleep(Duration::from_millis(200)).await;
    assert!(row(&server, id).await.is_none());

    server.state.cache.flush_all().await;
    wait_for_row(&server, id, true).await;
    cleanup(&server, id).await;
}

/// `docs/plans/apply-random.md` AR3: the rolled random base bonuses of an item go to their nine columns as they are
/// (a minus value, the new apply types 214..244, a path above 2) and come back the same when the item is loaded.
#[tokio::test]
#[ignore = "needs MariaDB: run tools/test-db.sh"]
async fn rolled_random_bonuses_are_stored_in_their_columns_and_load_back() {
    use hyunasf_protocol::apply_types::{APPLY_ATTBONUS_STONE, APPLY_SUNGMA_IMMUNE};
    use hyunasf_protocol::generated::tables::PlayerItemApplyRandom;
    let server = start_server_with_database().await;
    let mut peer = TestPeer::connect(&server).await;
    let id = 900_000_040;
    cleanup(&server, id).await;

    let mut rolled = item(id, SAFEBOX, 9_000_063);
    rolled.apply_random = [
        PlayerItemApplyRandom { kind: 8, value: -15, path: 1 },
        PlayerItemApplyRandom { kind: APPLY_ATTBONUS_STONE as u8, value: 32767, path: 2 },
        PlayerItemApplyRandom { kind: APPLY_SUNGMA_IMMUNE as u8, value: 7, path: 11 },
    ];
    peer.send_packet(game_to_db::ITEM_SAVE, 0, &rolled).await;
    wait_for_row(&server, id, true).await;
    let columns = sqlx::query(
        "SELECT random_apply_type0, random_apply_value0, random_apply_path0, random_apply_type1, random_apply_value1, random_apply_path1, \
         random_apply_type2, random_apply_value2, random_apply_path2 FROM item WHERE id=?",
    )
    .bind(id)
    .fetch_one(&server.state.pools.player)
    .await
    .unwrap();
    let stored: Vec<(u8, i16, u8)> = (0..3).map(|slot| (columns.get::<u8, _>(slot * 3), columns.get::<i16, _>(slot * 3 + 1), columns.get::<u8, _>(slot * 3 + 2))).collect();
    assert_eq!(stored, vec![(8, -15, 1), (214, 32767, 2), (242, 7, 11)]);

    let loaded = server.state.items.load_for_window(9_000_063, "SAFEBOX").await.unwrap();
    assert_eq!(loaded, vec![rolled.clone()], "the whole item comes back, the rolls and the look after them included");

    // Saving again overwrites them (the UPDATE half of the upsert binds them too).
    let mut cleared = rolled.clone();
    cleared.apply_random[2] = PlayerItemApplyRandom::default();
    server.state.items.save(&cleared).await.unwrap();
    assert_eq!(server.state.items.load_for_window(9_000_063, "SAFEBOX").await.unwrap(), vec![cleared]);
    cleanup(&server, id).await;
}

/// A row from before the columns existed (written without them, so they hold their default 0) loads as an item that
/// rolled nothing (decision 4 of the plan: old items are not repaired).
#[tokio::test]
#[ignore = "needs MariaDB: run tools/test-db.sh"]
async fn an_item_row_without_rolls_loads_as_not_rolled() {
    let server = start_server_with_database().await;
    let id = 900_000_050;
    cleanup(&server, id).await;
    sqlx::query("INSERT INTO item (id, owner_id, `window`, pos, count, vnum, attrtype6, attrvalue6, look) VALUES (?, 9000064, 'INVENTORY', 4, 1, 363, 5, -3, 9)")
        .bind(id)
        .execute(&server.state.pools.player)
        .await
        .unwrap();
    let loaded = server.state.items.load_for_owner(9_000_064).await.unwrap();
    assert_eq!(loaded.len(), 1);
    assert_eq!(loaded[0].apply_random, PlayerItem::default().apply_random);
    assert_eq!((loaded[0].attr[6].kind, loaded[0].attr[6].value, loaded[0].look), (5, -3, 9), "the columns around them still line up");
    cleanup(&server, id).await;
}
