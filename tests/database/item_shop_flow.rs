//! Item shop against a real MariaDB (run with `tools/test-db.sh`): catalog, purchases with limits and stock,
//! the purchase log and gift codes.

mod common;

use futures::StreamExt;
use hyunasf_db_service::handlers::item_shop::initialize_item_shop;
use hyunasf_protocol::generated::headers::{db_to_game, game_to_db};
use hyunasf_protocol::generated::tables::{IShopData, IShopLogData};
use hyunasf_protocol::wire::{FixedCString, WireCodec};
use sqlx::Row;

use common::{TestPeer, TestServer, game_core_setup, start_server_with_item_shop};

const ACCOUNT: u32 = 2;
const HANDLE: u32 = 55;

fn buy_packet(item_id: i32, count: i32, log_open: bool) -> Vec<u8> {
    let mut payload = vec![2u8];
    payload.extend(ACCOUNT.to_le_bytes());
    payload.extend(FixedCString::<25>::from_text("shopper").to_wire_bytes());
    payload.extend(FixedCString::<16>::from_text("10.0.0.7").to_wire_bytes());
    payload.extend(item_id.to_le_bytes());
    payload.extend(count.to_le_bytes());
    payload.push(u8::from(log_open));
    payload
}

fn gift_packet(account: u32, unique: u32, gift_id: u32) -> Vec<u8> {
    let mut payload = vec![6u8];
    payload.extend(account.to_le_bytes());
    payload.extend(unique.to_le_bytes());
    payload.extend(777u32.to_le_bytes());
    payload.extend(FixedCString::<25>::from_text("giftee").to_wire_bytes());
    payload.extend(gift_id.to_le_bytes());
    payload
}

async fn cash(server: &TestServer) -> i64 {
    sqlx::query("SELECT CAST(cash AS SIGNED) FROM account WHERE id = ?").bind(ACCOUNT).fetch_one(&server.state.pools.account).await.unwrap().get(0)
}

/// Answer of one packet: `(result code, rest)`.
async fn answer(core: &mut TestPeer) -> (u8, Vec<u8>) {
    let frame = core.receive().await;
    assert_eq!((frame.header, frame.handle), (db_to_game::ITEMSHOP, HANDLE));
    (frame.payload[1], frame.payload[2..].to_vec())
}

async fn drain(peer: &mut TestPeer) {
    while tokio::time::timeout(std::time::Duration::from_millis(150), peer.framed.next()).await.is_ok() {}
}

#[tokio::test]
#[ignore = "needs MariaDB: run tools/test-db.sh"]
async fn the_shop_sells_with_limits_stock_logs_and_gift_codes() {
    let server = start_server_with_item_shop().await;
    let pool = server.state.pools.player.clone();
    for statement in ["DELETE FROM ishop_data", "DELETE FROM ishop_log WHERE accountID = 2", "DELETE FROM ishop_gift", "DELETE FROM ishop_gift_log", "DELETE FROM ishop_gift_trash"] {
        sqlx::query(statement).execute(&pool).await.unwrap();
    }
    // (id, sub category, price, discount, week limit, stock)
    for (id, sub, price, discount, week_limit, stock) in [(9001, 1, 100, 0, 0, -1), (9002, 2, 500, 20, 2, 3), (9003, 1, 50, 0, 0, 0)] {
        sqlx::query("INSERT INTO ishop_data (id, categoryType, categorySubType, itemVnum, itemPrice, discount, week_limit, maxSellCount, sellCount) VALUES (?, 1, ?, ?, ?, ?, ?, ?, 0)")
            .bind(id).bind(sub).bind(id + 1000).bind(price).bind(discount).bind(week_limit).bind(stock).execute(&pool).await.unwrap();
    }
    sqlx::query("UPDATE account SET cash = 1000 WHERE id = ?").bind(ACCOUNT).execute(&server.state.pools.account).await.unwrap();
    initialize_item_shop(&server.state).await;

    // A registering core receives the catalog.
    let mut first = TestPeer::connect(&server).await;
    first.send_setup(&game_core_setup(1, 31101)).await;
    let mut catalog_frames = Vec::new();
    while let Ok(Some(Ok(frame))) = tokio::time::timeout(std::time::Duration::from_millis(300), first.framed.next()).await {
        if frame.header == db_to_game::ITEMSHOP {
            catalog_frames.push(frame);
        }
    }
    assert_eq!(catalog_frames.len(), 1);
    let load = &catalog_frames[0].payload;
    assert_eq!((load[0], load[5], &load[6..10]), (0, 0, &1i32.to_le_bytes()[..]), "load packet, not pushed, one category");
    let mut second = TestPeer::connect(&server).await;
    second.send_setup(&game_core_setup(2, 31103)).await;
    drain(&mut second).await;
    drain(&mut first).await;

    // A reload is pushed to every core.
    first.send(game_to_db::ITEMSHOP, vec![4]).await;
    for peer in [&mut first, &mut second] {
        let frame = peer.receive().await;
        assert_eq!((frame.header, frame.payload[0], frame.payload[5]), (db_to_game::ITEMSHOP, 0, 1));
    }

    // Nothing bought yet.
    first.send_with_handle(game_to_db::ITEMSHOP, HANDLE, [vec![1], ACCOUNT.to_le_bytes().to_vec()].concat()).await;
    let frame = first.receive().await;
    assert_eq!((frame.header, frame.payload[0], i32::from_le_bytes(frame.payload[1..5].try_into().unwrap())), (db_to_game::ITEMSHOP, 1, 0));

    // An unlimited item: 2 x 100 cash, the answer carries the log entry because the log is open.
    first.send_with_handle(game_to_db::ITEMSHOP, HANDLE, buy_packet(9001, 2, true)).await;
    let (code, rest) = answer(&mut first).await;
    assert_eq!(code, 3);
    assert_eq!(rest[0], 1, "log is open");
    assert_eq!(i64::from_le_bytes(rest[9..17].try_into().unwrap()), 200);
    let log = IShopLogData::decode(&mut &rest[rest.len() - <IShopLogData as WireCodec>::WIRE_SIZE..]).unwrap();
    assert_eq!((log.item_id, log.item_vnum, log.item_count, log.item_price, log.buy_date.to_text_lossy().len()), (9001, 10_001, 2, 200, 19));
    assert_eq!(cash(&server).await, 800);
    let sold: i64 = sqlx::query("SELECT CAST(sellCount AS SIGNED) FROM ishop_data WHERE id = 9001").fetch_one(&pool).await.unwrap().get(0);
    assert_eq!(sold, 1);

    // The log lists it.
    first.send_with_handle(game_to_db::ITEMSHOP, HANDLE, [vec![1], ACCOUNT.to_le_bytes().to_vec()].concat()).await;
    let frame = first.receive().await;
    assert_eq!(i32::from_le_bytes(frame.payload[1..5].try_into().unwrap()), 1);

    // A discounted item with limited stock: 500 - 20 % = 400; the buyer also gets the new stock.
    first.send_with_handle(game_to_db::ITEMSHOP, HANDLE, buy_packet(9002, 1, false)).await;
    assert_eq!(answer(&mut first).await.0, 3);
    let update = first.receive().await;
    assert_eq!((update.header, update.payload[0]), (db_to_game::ITEMSHOP, 5));
    let updated = IShopData::decode(&mut &update.payload[1..]).unwrap();
    assert_eq!((updated.id, updated.max_sell_count, updated.sell_count), (9002, 2, 1));
    assert_eq!(cash(&server).await, 400);

    // The weekly limit (2): one more piece is fine, two are refused without costing anything.
    // (The cash check comes first: two pieces cost 800, so enough cash is needed to reach the limit check.)
    first.send_with_handle(game_to_db::ITEMSHOP, HANDLE, buy_packet(9002, 2, false)).await;
    assert_eq!(answer(&mut first).await.0, 0, "800 cash needed, only 400 there");
    sqlx::query("UPDATE account SET cash = 1000 WHERE id = ?").bind(ACCOUNT).execute(&server.state.pools.account).await.unwrap();
    first.send_with_handle(game_to_db::ITEMSHOP, HANDLE, buy_packet(9002, 2, false)).await;
    let (code, rest) = answer(&mut first).await;
    assert_eq!((code, i32::from_le_bytes(rest[..4].try_into().unwrap())), (1, 2));
    assert_eq!(cash(&server).await, 1000, "a refused purchase costs nothing");
    sqlx::query("UPDATE account SET cash = 400 WHERE id = ?").bind(ACCOUNT).execute(&server.state.pools.account).await.unwrap();
    first.send_with_handle(game_to_db::ITEMSHOP, HANDLE, buy_packet(9002, 1, false)).await;
    assert_eq!(answer(&mut first).await.0, 3);
    first.receive().await; // stock update
    assert_eq!(cash(&server).await, 0);
    // The refused purchase above did not use up stock: 3 - 2 bought = 1 left.
    let stock: i64 = sqlx::query("SELECT CAST(maxSellCount AS SIGNED) FROM ishop_data WHERE id = 9002").fetch_one(&pool).await.unwrap().get(0);
    assert_eq!(stock, 1);
    sqlx::query("UPDATE account SET cash = 400 WHERE id = ?").bind(ACCOUNT).execute(&server.state.pools.account).await.unwrap();
    first.send_with_handle(game_to_db::ITEMSHOP, HANDLE, buy_packet(9002, 1, false)).await;
    assert_eq!(answer(&mut first).await.0, 1, "week limit reached");
    sqlx::query("UPDATE account SET cash = 0 WHERE id = ?").bind(ACCOUNT).execute(&server.state.pools.account).await.unwrap();

    // Not enough cash, sold out, and requests that get no answer at all.
    first.send_with_handle(game_to_db::ITEMSHOP, HANDLE, buy_packet(9001, 1, false)).await;
    assert_eq!(answer(&mut first).await.0, 0);
    first.send_with_handle(game_to_db::ITEMSHOP, HANDLE, buy_packet(9003, 1, false)).await;
    assert_eq!(answer(&mut first).await.0, 4);
    for packet in [buy_packet(424_242, 1, false), buy_packet(9001, 0, false), buy_packet(9001, 21, false)] {
        first.send_with_handle(game_to_db::ITEMSHOP, HANDLE, packet).await;
    }
    first.expect_silence().await;

    // Gift codes.
    let gift = |id: u32, limit: u32, start: &str, expire: &str| {
        let (start, expire) = (start.to_string(), expire.to_string());
        let pool = pool.clone();
        async move {
            sqlx::query(&format!("INSERT INTO ishop_gift (id, code, total_usage_count, gift_type, gift_value, gift_count, start_date, expire_date) VALUES (?, 'CODE', ?, 2, 4242, 5, {start}, {expire})"))
                .bind(id).bind(limit).execute(&pool).await.unwrap();
        }
    };
    gift(9501, 1, "DATE_SUB(NOW(), INTERVAL 1 DAY)", "DATE_ADD(NOW(), INTERVAL 1 DAY)").await; // single use
    gift(9502, 5, "DATE_SUB(NOW(), INTERVAL 1 DAY)", "DATE_ADD(NOW(), INTERVAL 1 DAY)").await;
    gift(9503, 5, "DATE_ADD(NOW(), INTERVAL 1 DAY)", "DATE_ADD(NOW(), INTERVAL 2 DAY)").await; // not started
    gift(9504, 5, "DATE_SUB(NOW(), INTERVAL 2 DAY)", "DATE_SUB(NOW(), INTERVAL 1 DAY)").await; // expired
    gift(9505, 1, "DATE_SUB(NOW(), INTERVAL 1 DAY)", "DATE_ADD(NOW(), INTERVAL 1 DAY)").await;
    sqlx::query("INSERT INTO ishop_gift_log (id, code, account_id, unique_id, pid, name) VALUES (9505, 'CODE', 99, 99, 1, 'earlier')").execute(&pool).await.unwrap();

    let redeem = |account: u32, unique: u32, id: u32| (gift_packet(account, unique, id), id);
    for (account, unique, id, expected_code) in [(ACCOUNT, 1, 9501, 99u8), (ACCOUNT, 1, 9501, 6), (ACCOUNT, 1, 9502, 99), (ACCOUNT, 2, 9502, 5), (3, 1, 9502, 5), (3, 3, 9502, 99), (ACCOUNT, 1, 9503, 2), (ACCOUNT, 1, 9504, 3), (ACCOUNT, 1, 9505, 4), (ACCOUNT, 1, 99_999, 6)] {
        let (packet, _) = redeem(account, unique, id);
        first.send_with_handle(game_to_db::ITEMSHOP, HANDLE, packet).await;
        let (code, rest) = answer(&mut first).await;
        assert_eq!(code, expected_code, "gift {id} for account {account} / machine {unique}");
        if code == 99 {
            // player id, gift type, value, count
            assert_eq!((u32::from_le_bytes(rest[..4].try_into().unwrap()), rest[4], u32::from_le_bytes(rest[5..9].try_into().unwrap()), u32::from_le_bytes(rest[9..13].try_into().unwrap())), (777, 2, 4242, 5));
        }
    }
    // The single use gift moved to the trash table.
    let (live, trash): (i64, i64) = (
        sqlx::query("SELECT COUNT(*) FROM ishop_gift WHERE id = 9501").fetch_one(&pool).await.unwrap().get(0),
        sqlx::query("SELECT COUNT(*) FROM ishop_gift_trash WHERE id = 9501").fetch_one(&pool).await.unwrap().get(0),
    );
    assert_eq!((live, trash), (0, 1));
}
