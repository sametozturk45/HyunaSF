//! Marriage and wedding packets against a real MariaDB (run with `tools/test-db.sh`).

mod common;

use futures::StreamExt;
use hyunasf_db_service::handlers::marriage::{initialize_marriages, run_marriage_timers_once};
use hyunasf_protocol::generated::common_packets::{MarriageAdd, MarriageRemove, MarriageUpdate, WeddingEnd, WeddingReady, WeddingRequest, WeddingStart};
use hyunasf_protocol::generated::headers::{db_to_game, game_to_db};
use hyunasf_protocol::wire::{FixedCString, WireCodec};
use sqlx::Row;

use common::{TestPeer, TestServer, game_core_setup, start_server_with_marriages};

const LOW: u32 = 980_001;
const HIGH: u32 = 980_002;
const OTHER: u32 = 980_003;

async fn core(server: &TestServer, channel: u8, port: u16) -> TestPeer {
    let mut peer = TestPeer::connect(server).await;
    peer.send_setup(&game_core_setup(channel, port)).await;
    drain(&mut peer).await;
    peer
}

async fn drain(peer: &mut TestPeer) {
    while tokio::time::timeout(std::time::Duration::from_millis(150), peer.framed.next()).await.is_ok() {}
}

async fn both_receive<T: WireCodec>(first: &mut TestPeer, second: &mut TestPeer, header: u8) -> T {
    let mut decoded = Vec::new();
    for peer in [first, second] {
        let frame = peer.receive().await;
        assert_eq!(frame.header, header, "unexpected frame");
        decoded.push(T::decode(&mut &frame.payload[..]).unwrap());
    }
    decoded.remove(0)
}

async fn count(pool: &sqlx::MySqlPool, statement: &str) -> i64 {
    sqlx::query(statement).fetch_one(pool).await.unwrap().get::<i64, _>(0)
}

#[tokio::test]
#[ignore = "needs MariaDB: run tools/test-db.sh"]
async fn couples_weddings_and_engagements_follow_the_original_rules() {
    let server = start_server_with_marriages().await;
    let pool = server.state.pools.player.clone();
    for statement in ["DELETE FROM marriage WHERE pid1 >= 980000 AND pid1 < 981000", "DELETE FROM player WHERE id IN (980001, 980002, 980003)"] {
        sqlx::query(statement).execute(&pool).await.unwrap();
    }
    for (id, name) in [(LOW, "bridelow"), (HIGH, "groomhigh"), (OTHER, "bystander")] {
        sqlx::query("INSERT INTO player (id, account_id, name, level, job) VALUES (?, 980100, ?, 30, 1)").bind(id).bind(name).execute(&pool).await.unwrap();
    }
    let mut first = core(&server, 1, 30801).await;
    let mut second = core(&server, 2, 30803).await;
    for peer in [&mut first, &mut second] {
        drain(peer).await;
    }

    // An engagement is stored with ascending ids and the names follow their players.
    let add = MarriageAdd { pid1: HIGH, pid2: LOW, t_marry_time: 0, name1: FixedCString::from_text("groomhigh"), name2: FixedCString::from_text("bridelow") };
    first.send_packet(game_to_db::MARRIAGE_ADD, 0, &add).await;
    let announced: MarriageAdd = both_receive(&mut first, &mut second, db_to_game::MARRIAGE_ADD).await;
    assert_eq!((announced.pid1, announced.pid2, announced.name1.to_text_lossy().as_str(), announced.name2.to_text_lossy().as_str()), (LOW, HIGH, "bridelow", "groomhigh"));
    assert_eq!(count(&pool, "SELECT COUNT(*) FROM marriage WHERE pid1 = 980001 AND pid2 = 980002 AND is_married = 0").await, 1);

    // Nobody can be engaged twice.
    first.send_packet(game_to_db::MARRIAGE_ADD, 0, &MarriageAdd { pid1: LOW, pid2: OTHER, t_marry_time: 0, name1: FixedCString::from_text("x"), name2: FixedCString::from_text("y") }).await;
    first.expect_silence().await;

    // Updates: a real change is announced (ids ascending), a no-op and a wrong couple are not.
    let update = MarriageUpdate { pid1: HIGH, pid2: LOW, love_point: 40, married: 0 };
    first.send_packet(game_to_db::MARRIAGE_UPDATE, 0, &update).await;
    let announced: MarriageUpdate = both_receive(&mut first, &mut second, db_to_game::MARRIAGE_UPDATE).await;
    assert_eq!((announced.pid1, announced.pid2, announced.love_point), (LOW, HIGH, 40));
    first.send_packet(game_to_db::MARRIAGE_UPDATE, 0, &update).await;
    first.send_packet(game_to_db::MARRIAGE_UPDATE, 0, &MarriageUpdate { pid1: LOW, pid2: OTHER, love_point: 1, married: 0 }).await;
    first.expect_silence().await;

    // A wedding: request and ready are relayed, the start follows five seconds after ready.
    let request = WeddingRequest { pid1: LOW, pid2: HIGH };
    first.send_packet(game_to_db::WEDDING_REQUEST, 0, &request).await;
    assert_eq!(both_receive::<WeddingRequest>(&mut first, &mut second, db_to_game::WEDDING_REQUEST).await, request);
    let ready = WeddingReady { pid1: LOW, pid2: HIGH, map_index: 42 };
    first.send_packet(game_to_db::WEDDING_READY, 0, &ready).await;
    assert_eq!(both_receive::<WeddingReady>(&mut first, &mut second, db_to_game::WEDDING_READY).await, ready);
    tokio::time::sleep(std::time::Duration::from_millis(5200)).await;
    run_marriage_timers_once(&server.state).await;
    let start: WeddingStart = both_receive(&mut first, &mut second, db_to_game::WEDDING_START).await;
    assert_eq!((start.pid1, start.pid2), (LOW, HIGH));

    // A core registering during the wedding gets the couple and the running wedding replayed.
    let mut late = TestPeer::connect(&server).await;
    late.send_setup(&game_core_setup(1, 30807)).await;
    let mut headers = Vec::new();
    while let Ok(Some(Ok(frame))) = tokio::time::timeout(std::time::Duration::from_millis(300), late.framed.next()).await {
        headers.push(frame.header);
    }
    let relevant: Vec<u8> = headers.into_iter().filter(|header| [db_to_game::MARRIAGE_ADD, db_to_game::MARRIAGE_UPDATE, db_to_game::WEDDING_READY, db_to_game::WEDDING_START].contains(header)).collect();
    assert_eq!(relevant, vec![db_to_game::MARRIAGE_ADD, db_to_game::MARRIAGE_UPDATE, db_to_game::WEDDING_READY, db_to_game::WEDDING_START]);
    drain(&mut first).await;
    drain(&mut second).await;

    // The wedding is ended by a core, and ending it twice is only logged.
    let end = WeddingEnd { pid1: LOW, pid2: HIGH };
    first.send_packet(game_to_db::WEDDING_END, 0, &end).await;
    assert_eq!(both_receive::<WeddingEnd>(&mut first, &mut second, db_to_game::WEDDING_END).await, end);
    first.send_packet(game_to_db::WEDDING_END, 0, &end).await;
    first.expect_silence().await;

    // The couple marries; breaking off is then still possible through the explicit packets.
    first.send_packet(game_to_db::MARRIAGE_UPDATE, 0, &MarriageUpdate { pid1: LOW, pid2: HIGH, love_point: 40, married: 1 }).await;
    both_receive::<MarriageUpdate>(&mut first, &mut second, db_to_game::MARRIAGE_UPDATE).await;
    assert_eq!(count(&pool, "SELECT COUNT(*) FROM marriage WHERE pid1 = 980001 AND is_married = 1").await, 1);

    // Another engagement whose wedding runs out without a marriage is dissolved by the timer.
    first.send_packet(game_to_db::MARRIAGE_ADD, 0, &MarriageAdd { pid1: OTHER, pid2: 980_004, t_marry_time: 0, name1: FixedCString::from_text("bystander"), name2: FixedCString::from_text("guest") }).await;
    both_receive::<MarriageAdd>(&mut first, &mut second, db_to_game::MARRIAGE_ADD).await;
    let now = u32::try_from(std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_secs()).unwrap();
    // A wedding that "began" two hours ago: it starts and is already over on the next pass.
    server.state.weddings.lock().unwrap().ready(now - 7200, 1, OTHER, 980_004);
    run_marriage_timers_once(&server.state).await;
    assert_eq!(both_receive::<WeddingStart>(&mut first, &mut second, db_to_game::WEDDING_START).await.pid1, OTHER);
    run_marriage_timers_once(&server.state).await;
    assert_eq!(both_receive::<WeddingEnd>(&mut first, &mut second, db_to_game::WEDDING_END).await.pid1, OTHER);
    let removed: MarriageRemove = both_receive(&mut first, &mut second, db_to_game::MARRIAGE_REMOVE).await;
    assert_eq!((removed.pid1, removed.pid2), (OTHER, 980_004));
    assert_eq!(count(&pool, "SELECT COUNT(*) FROM marriage WHERE pid1 = 980003").await, 0);

    // The married couple is removed on request; a second removal is refused.
    first.send_packet(game_to_db::MARRIAGE_REMOVE, 0, &MarriageRemove { pid1: HIGH, pid2: LOW }).await;
    let removed: MarriageRemove = both_receive(&mut first, &mut second, db_to_game::MARRIAGE_REMOVE).await;
    assert_eq!((removed.pid1, removed.pid2), (LOW, HIGH));
    first.send_packet(game_to_db::MARRIAGE_REMOVE, 0, &removed).await;
    first.expect_silence().await;

    // Boot: engagements are dropped, marriages are read back with names.
    sqlx::query("INSERT INTO marriage (pid1, pid2, love_point, time, is_married) VALUES (980001, 980002, 7, 100, 1), (980003, 980004, 0, 100, 0)").execute(&pool).await.unwrap();
    initialize_marriages(&server.state).await.unwrap();
    {
        let book = server.state.marriages.lock().unwrap();
        let marriage = book.get(LOW).expect("married couple is loaded");
        assert_eq!((marriage.love_point, marriage.name1.as_str(), marriage.name2.as_str()), (7, "bridelow", "groomhigh"));
        assert!(book.get(OTHER).is_none());
    }
    assert_eq!(count(&pool, "SELECT COUNT(*) FROM marriage WHERE pid1 = 980003").await, 0, "engagements do not survive a restart");
    sqlx::query("DELETE FROM marriage WHERE pid1 >= 980000 AND pid1 < 981000").execute(&pool).await.unwrap();
}
