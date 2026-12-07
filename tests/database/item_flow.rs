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
