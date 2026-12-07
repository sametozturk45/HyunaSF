//! Small helper packets against a real MariaDB (run with `tools/test-db.sh`): horse names, event flags,
//! channel status, money log, chat blocks and cash charges.

mod common;

use hyunasf_db_service::handlers::economy::deliver_money_log;
use hyunasf_protocol::generated::common_packets::{BlockChat, MoneyLog, SetEventFlag, UpdateHorseName};
use hyunasf_protocol::generated::headers::{db_to_game, game_to_db};
use hyunasf_protocol::generated::tables::{ChannelStatus, RequestChargeCash};
use hyunasf_protocol::wire::{FixedCString, WireCodec};
use futures::StreamExt;
use sqlx::Row;

use common::{TestPeer, TestServer, game_core_setup, start_server_with_database, start_server_with_event_flags};

/// A core that finished its setup (its location frame is consumed).
async fn core(server: &TestServer, channel: u8, port: u16) -> TestPeer {
    let mut peer = TestPeer::connect(server).await;
    peer.send_setup(&game_core_setup(channel, port)).await;
    peer.receive().await; // DG_MAP_LOCATIONS
    peer
}

/// Reads and drops whatever a set-up produced (map locations, P2P announcements, replayed event flags)
/// until the connection is quiet for a moment.
async fn drain_replayed_flags(peer: &mut TestPeer) {
    while tokio::time::timeout(std::time::Duration::from_millis(150), peer.framed.next()).await.is_ok() {}
}

/// Frames of one peer are processed in order, and the db answers channel status requests without side
/// effects, so this round trip proves that everything sent before it has been handled.
async fn sync(peer: &mut TestPeer) {
    peer.send(game_to_db::REQUEST_CHANNELSTATUS, vec![]).await;
    loop {
        if peer.receive().await.header == db_to_game::RESPOND_CHANNELSTATUS {
            return;
        }
    }
}

#[tokio::test]
#[ignore = "needs MariaDB: run tools/test-db.sh"]
async fn horse_names_are_stored_forwarded_to_other_cores_and_served() {
    let server = start_server_with_database().await;
    let mut first = core(&server, 1, 30301).await;
    let mut second = core(&server, 2, 30303).await;
    // The second core's setup announced itself to the first one.
    drain_replayed_flags(&mut first).await;
    drain_replayed_flags(&mut second).await;

    let update = UpdateHorseName { player_id: 930_001, horse_name: FixedCString::from_text("Shadowfax") };
    first.send_packet(game_to_db::UPDATE_HORSE_NAME, 0, &update).await;
    let forwarded = second.receive().await;
    assert_eq!(forwarded.header, db_to_game::UPDATE_HORSE_NAME);
    assert_eq!(UpdateHorseName::decode(&mut &forwarded.payload[..]).unwrap(), update);
    first.expect_silence().await; // the sender is excluded

    second.send(game_to_db::REQ_HORSE_NAME, 930_001u32.to_le_bytes().to_vec()).await;
    let answer = second.receive().await;
    assert_eq!(answer.header, db_to_game::ACK_HORSE_NAME);
    assert_eq!(UpdateHorseName::decode(&mut &answer.payload[..]).unwrap(), update);

    second.send(game_to_db::REQ_HORSE_NAME, 930_999u32.to_le_bytes().to_vec()).await;
    let unnamed = UpdateHorseName::decode(&mut &second.receive().await.payload[..]).unwrap();
    assert_eq!((unnamed.player_id, unnamed.horse_name.to_text_lossy()), (930_999, String::new()));
}

#[tokio::test]
#[ignore = "needs MariaDB: run tools/test-db.sh"]
async fn event_flags_reach_every_core_are_persisted_and_replayed_on_setup() {
    let server = start_server_with_event_flags().await;
    let mut first = core(&server, 1, 30311).await;
    let mut second = core(&server, 2, 30313).await;
    // Announcements and replayed flags of earlier runs may sit in front of the frames this test waits for.
    drain_replayed_flags(&mut first).await;
    drain_replayed_flags(&mut second).await;

    let flag = |name: &str, value: i32| SetEventFlag { flag_name: FixedCString::from_text(name), value };
    first.send_packet(game_to_db::SET_EVENT_FLAG, 0, &flag("t_flow_flag", 7)).await;
    // Including the sender.
    for peer in [&mut first, &mut second] {
        let frame = peer.receive().await;
        assert_eq!(frame.header, db_to_game::SET_EVENT_FLAG);
        assert_eq!(SetEventFlag::decode(&mut &frame.payload[..]).unwrap(), flag("t_flow_flag", 7));
    }
    // A transient flag is forwarded but never stored.
    first.send_packet(game_to_db::SET_EVENT_FLAG, 0, &flag("t_flow_track_1", 1)).await;
    assert_eq!(first.receive().await.header, db_to_game::SET_EVENT_FLAG);
    sync(&mut first).await;

    let stored = sqlx::query("SELECT szName, CAST(lValue AS SIGNED) FROM quest WHERE dwPID = 0 AND szName LIKE 't_flow%'")
        .fetch_all(&server.state.pools.player)
        .await
        .unwrap();
    assert_eq!(stored.len(), 1, "only the persistent flag is stored");
    assert_eq!(stored[0].get::<i64, _>(1), 7);
    assert_eq!(server.state.event_flags.get("t_flow_flag"), 7);

    // A core that sets up later gets the flag replayed.
    let mut late = TestPeer::connect(&server).await;
    late.send_setup(&game_core_setup(3, 30315)).await;
    let mut seen = false;
    for _ in 0..20 {
        let frame = late.receive().await;
        if frame.header == db_to_game::SET_EVENT_FLAG && SetEventFlag::decode(&mut &frame.payload[..]).unwrap() == flag("t_flow_flag", 7) {
            seen = true;
            break;
        }
    }
    assert!(seen, "the late core was not told about the event flag");
    sqlx::query("DELETE FROM quest WHERE dwPID = 0 AND szName LIKE 't_flow%'").execute(&server.state.pools.player).await.unwrap();
}

#[tokio::test]
#[ignore = "needs MariaDB: run tools/test-db.sh"]
async fn channel_status_is_reported_in_port_order() {
    let server = start_server_with_database().await;
    let mut peer = core(&server, 1, 30321).await;
    for (port, status) in [(13_002u16, 1u8), (13_001, 2), (13_002, 3)] {
        peer.send_packet(game_to_db::UPDATE_CHANNELSTATUS, 0, &ChannelStatus { port, status }).await;
    }
    peer.send_with_handle(game_to_db::REQUEST_CHANNELSTATUS, 4, vec![]).await;
    let reply = peer.receive().await;
    assert_eq!((reply.header, reply.handle), (db_to_game::RESPOND_CHANNELSTATUS, 4));
    let mut payload = &reply.payload[..];
    assert_eq!(i32::decode(&mut payload).unwrap(), 2);
    let entries: Vec<ChannelStatus> = (0..2).map(|_| ChannelStatus::decode(&mut payload).unwrap()).collect();
    assert_eq!(entries, vec![ChannelStatus { port: 13_001, status: 2 }, ChannelStatus { port: 13_002, status: 3 }]);
}

#[tokio::test]
#[ignore = "needs MariaDB: run tools/test-db.sh"]
async fn money_log_totals_are_delivered_to_the_newest_core() {
    let server = start_server_with_database().await;
    let mut older = core(&server, 1, 30331).await;
    let mut newest = core(&server, 2, 30333).await;
    drain_replayed_flags(&mut older).await;
    drain_replayed_flags(&mut newest).await;

    for (kind, vnum, gold) in [(1u8, 10u32, 100i32), (1, 10, 50), (2, 5, -3)] {
        older.send_packet(game_to_db::MONEY_LOG, 0, &MoneyLog { kind, vnum, gold }).await;
    }
    sync(&mut older).await;
    deliver_money_log(&server.state);

    let mut delivered = Vec::new();
    for _ in 0..2 {
        let frame = newest.receive().await;
        assert_eq!(frame.header, db_to_game::MONEY_LOG);
        delivered.push(MoneyLog::decode(&mut &frame.payload[..]).unwrap());
    }
    assert_eq!(delivered, vec![MoneyLog { kind: 1, vnum: 10, gold: 150 }, MoneyLog { kind: 2, vnum: 5, gold: -3 }]);
    older.expect_silence().await;
}

#[tokio::test]
#[ignore = "needs MariaDB: run tools/test-db.sh"]
async fn chat_block_adds_an_affect_and_cash_is_charged() {
    let server = start_server_with_database().await;
    let mut peer = core(&server, 1, 30341).await;
    let pool = &server.state.pools.player;

    // Character "sdfh" (id 2) exists in the seed data.
    sqlx::query("DELETE FROM affect WHERE dwPID = 2 AND bType = 223").execute(pool).await.unwrap();
    peer.send_packet(game_to_db::BLOCK_CHAT, 0, &BlockChat { name: FixedCString::from_text("sdfh"), duration: 600 }).await;
    peer.send_packet(game_to_db::BLOCK_CHAT, 0, &BlockChat { name: FixedCString::from_text("nobody-by-that-name"), duration: 600 }).await;

    let cash = || async {
        sqlx::query("SELECT CAST(cash AS SIGNED) FROM account WHERE id = 2").fetch_one(&server.state.pools.account).await.unwrap().get::<i64, _>(0)
    };
    let before = cash().await;
    let mileage = || async {
        sqlx::query("SELECT CAST(mileage AS SIGNED) FROM account WHERE id = 2").fetch_one(&server.state.pools.account).await.unwrap().get::<i64, _>(0)
    };
    let mileage_before = mileage().await;
    peer.send_packet(game_to_db::REQUEST_CHARGE_CASH, 0, &RequestChargeCash { aid: 2, amount: 7, e_charge_type: 0 }).await;
    peer.send_packet(game_to_db::REQUEST_CHARGE_CASH, 0, &RequestChargeCash { aid: 2, amount: 3, e_charge_type: 1 }).await; // mileage
    peer.send_packet(game_to_db::REQUEST_CHARGE_CASH, 0, &RequestChargeCash { aid: 2, amount: 1000, e_charge_type: 9 }).await; // invalid type
    sync(&mut peer).await;

    let affects = sqlx::query("SELECT CAST(lDuration AS SIGNED) FROM affect WHERE dwPID = 2 AND bType = 223").fetch_all(pool).await.unwrap();
    assert_eq!(affects.len(), 1);
    assert_eq!(affects[0].get::<i64, _>(0), 600);
    assert_eq!(cash().await, before + 7, "the invalid charge type must change nothing");
    assert_eq!(mileage().await, mileage_before + 3);
    sqlx::query("DELETE FROM affect WHERE dwPID = 2 AND bType = 223").execute(pool).await.unwrap();
}

#[tokio::test]
#[ignore = "needs MariaDB: run tools/test-db.sh"]
async fn price_lists_merge_updates_and_are_written_when_flushed() {
    use hyunasf_protocol::generated::common_packets::MyshopPricelistHeader;
    use hyunasf_protocol::generated::tables::{ItemPriceInfo, ItemPriceListTable};

    let server = start_server_with_database().await;
    let mut peer = core(&server, 1, 30351).await;
    let pool = &server.state.pools.player;
    let owner = 935_001u32;
    sqlx::query("DELETE FROM myshop_pricelist WHERE owner_id = ?").bind(owner).execute(pool).await.unwrap();
    sqlx::query("INSERT INTO myshop_pricelist (owner_id, item_vnum, price) VALUES (?, 1, 100), (?, 2, 200)").bind(owner).bind(owner).execute(pool).await.unwrap();

    let table = |entries: &[(u32, u32)]| {
        let mut table = ItemPriceListTable { owner_id: owner, count: entries.len() as u8, ..ItemPriceListTable::default() };
        for (slot, (vnum, price)) in table.price_info.iter_mut().zip(entries) {
            *slot = ItemPriceInfo { vnum: *vnum, price: *price };
        }
        table
    };
    // Vnum 2 gets a new price, vnum 3 is new, vnum 1 is untouched (read from SQL on the cache miss).
    peer.send_packet(game_to_db::MYSHOP_PRICELIST_UPDATE, 0, &table(&[(2, 250), (3, 300)])).await;
    peer.send_with_handle(game_to_db::MYSHOP_PRICELIST_REQ, 8, owner.to_le_bytes().to_vec()).await;
    let reply = peer.receive().await;
    assert_eq!((reply.header, reply.handle), (db_to_game::MYSHOP_PRICELIST_RES, 8));
    let mut payload = &reply.payload[..];
    let header = MyshopPricelistHeader::decode(&mut payload).unwrap();
    assert_eq!((header.owner_id, header.count), (owner, 3));
    let entries: Vec<ItemPriceInfo> = (0..3).map(|_| ItemPriceInfo::decode(&mut payload).unwrap()).collect();
    assert_eq!(entries, vec![ItemPriceInfo { vnum: 2, price: 250 }, ItemPriceInfo { vnum: 3, price: 300 }, ItemPriceInfo { vnum: 1, price: 100 }]);

    // Write-behind: SQL still has the old rows until the cache is flushed.
    let rows = || async { sqlx::query("SELECT CAST(item_vnum AS SIGNED), CAST(price AS SIGNED) FROM myshop_pricelist WHERE owner_id = ? ORDER BY item_vnum").bind(owner).fetch_all(pool).await.unwrap() };
    assert_eq!(rows().await.len(), 2);
    server.state.cache.flush_all().await;
    let flushed: Vec<(i64, i64)> = rows().await.iter().map(|row| (row.get(0), row.get(1))).collect();
    assert_eq!(flushed, vec![(1, 100), (2, 250), (3, 300)]);
    sqlx::query("DELETE FROM myshop_pricelist WHERE owner_id = ?").bind(owner).execute(pool).await.unwrap();
}

#[tokio::test]
#[ignore = "needs MariaDB: run tools/test-db.sh"]
async fn privs_are_broadcast_stored_and_replayed_to_late_cores() {
    use hyunasf_protocol::generated::common_packets::{GiveCharacterPriv, GiveEmpirePriv, GiveGuildPriv};
    use hyunasf_protocol::generated::db_to_game::{ChangeCharacterPriv, ChangeEmpirePriv, ChangeGuildPriv};

    let server = start_server_with_event_flags().await;
    let mut older = core(&server, 1, 30361).await;
    let mut newest = core(&server, 2, 30363).await;
    drain_replayed_flags(&mut older).await;
    drain_replayed_flags(&mut newest).await;
    let pool = &server.state.pools.common;
    sqlx::query("DELETE FROM priv_settings WHERE id IN (936001, 3)").execute(pool).await.unwrap();

    older.send_packet(game_to_db::REQUEST_GUILD_PRIV, 0, &GiveGuildPriv { kind: 2, value: 40, guild_id: 936_001, duration_sec: 600 }).await;
    // Both cores are told; only the newest one (first in the broadcast order) is asked to log.
    let to_newest = newest.receive().await;
    let to_older = older.receive().await;
    assert_eq!((to_newest.header, to_older.header), (db_to_game::CHANGE_GUILD_PRIV, db_to_game::CHANGE_GUILD_PRIV));
    let (first, second) = (ChangeGuildPriv::decode(&mut &to_newest.payload[..]).unwrap(), ChangeGuildPriv::decode(&mut &to_older.payload[..]).unwrap());
    assert_eq!((first.guild_id, first.kind, first.value, first.log), (936_001, 2, 40, 1));
    assert_eq!(second.log, 0);
    assert!(first.end_time_sec > 0);

    // Empire and character privs; a second character priv of the same type is ignored (no broadcast).
    older.send_packet(game_to_db::REQUEST_EMPIRE_PRIV, 0, &GiveEmpirePriv { kind: 1, value: 25, empire: 3, duration_sec: 600 }).await;
    let frame = newest.receive().await;
    assert_eq!(frame.header, db_to_game::CHANGE_EMPIRE_PRIV);
    assert_eq!(ChangeEmpirePriv::decode(&mut &frame.payload[..]).unwrap().empire, 3);
    older.send_packet(game_to_db::REQUEST_CHARACTER_PRIV, 0, &GiveCharacterPriv { kind: 1, value: 10, pid: 936_001 }).await;
    older.send_packet(game_to_db::REQUEST_CHARACTER_PRIV, 0, &GiveCharacterPriv { kind: 1, value: 99, pid: 936_001 }).await;
    let frame = newest.receive().await;
    assert_eq!(ChangeCharacterPriv::decode(&mut &frame.payload[..]).unwrap().value, 10);
    sync(&mut newest).await;
    drain_replayed_flags(&mut older).await;

    // Stored for restarts (the PLAYER row is remembered with duration 0).
    let stored: i64 = sqlx::query("SELECT COUNT(*) FROM priv_settings WHERE (priv_type='GUILD' AND id=936001) OR (priv_type='EMPIRE' AND id=3)")
        .fetch_one(pool)
        .await
        .unwrap()
        .get(0);
    assert_eq!(stored, 2);

    // A core that sets up later gets the active privs replayed.
    let mut late = TestPeer::connect(&server).await;
    late.send_setup(&game_core_setup(3, 30365)).await;
    let mut headers = Vec::new();
    for _ in 0..12 {
        match tokio::time::timeout(std::time::Duration::from_millis(300), late.framed.next()).await {
            Ok(Some(Ok(frame))) => headers.push(frame.header),
            _ => break,
        }
    }
    for expected in [db_to_game::CHANGE_EMPIRE_PRIV, db_to_game::CHANGE_GUILD_PRIV, db_to_game::CHANGE_CHARACTER_PRIV] {
        assert!(headers.contains(&expected), "late core missed header {expected}: {headers:?}");
    }
    sqlx::query("DELETE FROM priv_settings WHERE id IN (936001, 3)").execute(pool).await.unwrap();
}
