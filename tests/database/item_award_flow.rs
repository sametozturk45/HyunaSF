//! Item award delivery against a real MariaDB (run with `tools/test-db.sh`).

mod common;

use hyunasf_db_service::boot::BootData;
use hyunasf_db_service::handlers::item_award::refresh_awards;
use hyunasf_protocol::generated::common_packets::{DeleteAwardID, ItemAwardInfromer};
use hyunasf_protocol::generated::headers::{db_to_game, game_to_db};
use hyunasf_protocol::generated::tables::{ItemIDRangeTable, ItemTable, PlayerItem, SafeboxLoadPacket, SafeboxTable};
use hyunasf_protocol::wire::{FixedCString, WireCodec};
use sqlx::Row;

use common::{TestPeer, game_core_setup, start_server_with_database};

const ACCOUNT_ID: u32 = 940_002;
const LOGIN: &str = "award_tester";

fn load_request() -> SafeboxLoadPacket {
    SafeboxLoadPacket { id: ACCOUNT_ID, login: FixedCString::from_text(LOGIN), password: FixedCString::from_text("000000") }
}

fn decode_load(payload: &[u8]) -> Vec<PlayerItem> {
    let mut input = payload;
    let table = SafeboxTable::decode(&mut input).unwrap();
    (0..table.item_count).map(|_| PlayerItem::decode(&mut input).unwrap()).collect()
}

#[tokio::test]
#[ignore = "needs MariaDB: run tools/test-db.sh"]
async fn awards_are_delivered_once_into_the_right_storage_and_gifts_are_announced() {
    let server = start_server_with_database().await;
    let pool = server.state.pools.player.clone();
    sqlx::query("DELETE FROM item_award WHERE login = ?").bind(LOGIN).execute(&pool).await.unwrap();
    sqlx::query("DELETE FROM item WHERE owner_id = ? AND `window` IN ('SAFEBOX','MALL')").bind(ACCOUNT_ID).execute(&pool).await.unwrap();
    sqlx::query("DELETE FROM safebox WHERE account_id = ?").bind(ACCOUNT_ID).execute(&pool).await.unwrap();

    // Two item sizes and an own item id range far away from real data.
    let item = |vnum: u32, size: u8| ItemTable { vnum, size, ..ItemTable::default() };
    server.state.set_boot_data(BootData { items: vec![item(27001, 1), item(27002, 2)], ..BootData::default() });
    server.state.own_item_ids.initialize(ItemIDRangeTable { min: 900_000_000, max: 900_000_100, usable_item_id_min: 900_000_001 });

    // (vnum, count, mall, why): a gift for the mall, a two-row item for the mall, an unknown vnum and a safebox award.
    let rows = [(27001u32, 3u32, 1, "[GIFT]hello"), (27002, 1, 1, ""), (99_999_999, 1, 1, ""), (27001, 1, 0, "")];
    let mut award_ids = Vec::new();
    for (vnum, count, mall, why) in rows {
        let result = sqlx::query("INSERT INTO item_award (login, vnum, count, mall, why) VALUES (?, ?, ?, ?, ?)")
            .bind(LOGIN).bind(vnum).bind(count).bind(mall).bind(why).execute(&pool).await.unwrap();
        award_ids.push(result.last_insert_id() as u32);
    }

    let mut core = TestPeer::connect(&server).await;
    core.send_setup(&game_core_setup(1, 30331)).await;
    core.receive().await; // DG_MAP_LOCATIONS

    // The refresh loads the rows and announces the gift to every core.
    refresh_awards(&server.state).await;
    let notice = loop {
        let frame = core.receive().await;
        if frame.header == db_to_game::ITEMAWARD_INFORMER {
            break ItemAwardInfromer::decode(&mut &frame.payload[..]).unwrap();
        }
    };
    assert_eq!((notice.login.to_text_lossy().as_str(), notice.command.to_text_lossy().as_str(), notice.vnum), (LOGIN, "GIFT", 27001));

    // Opening the mall delivers the two valid mall awards; the stack of 3 became 1 (not stackable).
    core.send_packet(game_to_db::MALL_LOAD, 1, &load_request()).await;
    let frame = core.receive().await;
    assert_eq!(frame.header, db_to_game::MALL_LOAD);
    let items = decode_load(&frame.payload);
    assert_eq!(items.iter().map(|item| (item.vnum, item.pos, item.count)).collect::<Vec<_>>(), vec![(27001, 0, 1), (27002, 1, 1)]);
    assert_eq!(items.iter().map(|item| item.id).collect::<Vec<_>>(), vec![900_000_001, 900_000_002]);

    // Stored with the account as owner, and the awards are stamped.
    let stored = sqlx::query("SELECT CAST(owner_id AS SIGNED), CAST(`window`+0 AS SIGNED) FROM item WHERE id = 900000001").fetch_one(&pool).await.unwrap();
    assert_eq!((stored.get::<i64, _>(0), stored.get::<i64, _>(1)), (i64::from(ACCOUNT_ID), 4));
    let taken: Vec<i64> = sqlx::query_scalar("SELECT CAST(taken_time IS NOT NULL AS SIGNED) FROM item_award WHERE login = ? ORDER BY id").bind(LOGIN).fetch_all(&pool).await.unwrap();
    assert_eq!(taken, vec![1, 1, 0, 0], "the unknown vnum and the safebox award stay queued");

    // A second load does not deliver anything again.
    core.send_packet(game_to_db::MALL_LOAD, 2, &load_request()).await;
    assert_eq!(decode_load(&core.receive().await.payload).len(), 2);

    // The safebox gets its own award.
    core.send_packet(game_to_db::SAFEBOX_LOAD, 3, &load_request()).await;
    let items = decode_load(&core.receive().await.payload);
    assert_eq!(items.iter().map(|item| (item.vnum, item.id)).collect::<Vec<_>>(), vec![(27001, 900_000_003)]);

    // Dismissing the gift icon forgets the award.
    assert_eq!(server.state.item_awards.gift_notices_for(LOGIN).len(), 1);
    core.send_packet(game_to_db::DELETE_AWARDID, 0, &DeleteAwardID { id: award_ids[0] }).await;
    core.send(game_to_db::REQUEST_CHANNELSTATUS, vec![]).await; // round trip: the delete has been handled
    while core.receive().await.header != db_to_game::RESPOND_CHANNELSTATUS {}
    assert!(server.state.item_awards.gift_notices_for(LOGIN).is_empty());
}
