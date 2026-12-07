//! Event manager against a real MariaDB (run with `tools/test-db.sh`).

mod common;

use futures::StreamExt;
use hyunasf_db_service::handlers::event_manager::{initialize_events, run_event_clock_second};
use hyunasf_protocol::generated::headers::{db_to_game, game_to_db};
use sqlx::Row;

use common::{TestPeer, TestServer, game_core_setup, start_server_with_events};

async fn drain(peer: &mut TestPeer) {
    while tokio::time::timeout(std::time::Duration::from_millis(150), peer.framed.next()).await.is_ok() {}
}

fn unix_now() -> i64 {
    i64::try_from(std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_secs()).unwrap()
}

async fn both_receive(first: &mut TestPeer, second: &mut TestPeer) -> Vec<u8> {
    let mut payloads = Vec::new();
    for peer in [first, second] {
        let frame = peer.receive().await;
        assert_eq!(frame.header, db_to_game::EVENT_MANAGER);
        payloads.push(frame.payload.to_vec());
    }
    assert_eq!(payloads[0], payloads[1]);
    payloads.remove(0)
}

async fn event_scalar(server: &TestServer, statement: &str) -> i64 {
    sqlx::query(statement).fetch_one(&server.state.pools.player).await.unwrap().get(0)
}

#[tokio::test]
#[ignore = "needs MariaDB: run tools/test-db.sh"]
async fn events_are_loaded_replayed_ended_and_switched_by_the_clock() {
    let server = start_server_with_events().await;
    let pool = server.state.pools.player.clone();
    sqlx::query("DELETE FROM event_table").execute(&pool).await.unwrap();
    // 1: a running event; 2: a running one whose end is decided by the cores; 3: long over.
    for (id, kind, start, end, values) in [
        (1, "EXP_EVENT", "DATE_SUB(NOW(), INTERVAL 1 HOUR)", "DATE_ADD(NOW(), INTERVAL 1 HOUR)", (5, 6, 7, 8)),
        (2, "EMPIRE_WAR_EVENT", "DATE_SUB(NOW(), INTERVAL 1 HOUR)", "DATE_ADD(NOW(), INTERVAL 1 HOUR)", (0, 0, 0, 0)),
        (3, "BONUS_EVENT", "DATE_SUB(NOW(), INTERVAL 90 DAY)", "DATE_SUB(NOW(), INTERVAL 80 DAY)", (0, 0, 0, 0)),
    ] {
        sqlx::query(&format!(
            "INSERT INTO event_table (id, eventIndex, startTime, endTime, empireFlag, channelFlag, value0, value1, value2, value3) VALUES (?, ?, {start}, {end}, 1, 2, ?, ?, ?, ?)"
        ))
        .bind(id).bind(kind).bind(values.0).bind(values.1).bind(values.2).bind(values.3).execute(&pool).await.unwrap();
    }
    initialize_events(&server.state, false, false).await;
    {
        let calendar = server.state.events.lock().unwrap();
        let events = calendar.events();
        assert_eq!(events.iter().map(|event| (event.id, event.status)).collect::<Vec<_>>(), vec![(1, true), (2, false)], "the old event is dropped, the dynamic one starts off");
        assert_eq!((events[0].empire, events[0].channel, events[0].value, events[0].event_idx), (1, 2, [5, 6, 7, 8], 13));
    }

    // A registering core gets the calendar.
    let mut first = TestPeer::connect(&server).await;
    first.send_setup(&game_core_setup(1, 31201)).await;
    let mut loads = Vec::new();
    while let Ok(Some(Ok(frame))) = tokio::time::timeout(std::time::Duration::from_millis(300), first.framed.next()).await {
        if frame.header == db_to_game::EVENT_MANAGER {
            loads.push(frame);
        }
    }
    assert_eq!(loads.len(), 1);
    assert_eq!((loads[0].payload[0], loads[0].payload[2]), (0, 0), "load packet, not requested by an operator");
    let mut second = TestPeer::connect(&server).await;
    second.send_setup(&game_core_setup(2, 31203)).await;
    drain(&mut second).await;
    drain(&mut first).await;

    // An operator reload goes to everybody.
    first.send(game_to_db::EVENT_MANAGER, vec![3]).await;
    let load = both_receive(&mut first, &mut second).await;
    assert_eq!((load[0], load[2]), (0, 1));

    // Ending a running event announces its switch-off and stores the end; ending a stopped one only stores it.
    first.send(game_to_db::EVENT_MANAGER, [vec![2], 1u32.to_le_bytes().to_vec()].concat()).await;
    let status = both_receive(&mut first, &mut second).await;
    assert_eq!((status[0], &status[1..5], status[5]), (1, &1u32.to_le_bytes()[..], 0));
    assert!(event_scalar(&server, "SELECT TIMESTAMPDIFF(SECOND, endTime, NOW()) FROM event_table WHERE id = 1").await.abs() <= 5);
    first.send(game_to_db::EVENT_MANAGER, [vec![2], 2u32.to_le_bytes().to_vec()].concat()).await;
    first.send(game_to_db::EVENT_MANAGER, [vec![2], 999u32.to_le_bytes().to_vec()].concat()).await;
    first.expect_silence().await;
    assert!(event_scalar(&server, "SELECT TIMESTAMPDIFF(SECOND, endTime, NOW()) FROM event_table WHERE id = 2").await.abs() <= 5);

    // The clock: an event switches on in its start second and off in its end second.
    let now = unix_now();
    sqlx::query("DELETE FROM event_table").execute(&pool).await.unwrap();
    sqlx::query("INSERT INTO event_table (id, eventIndex, startTime, endTime) VALUES (4, 'EXP_EVENT', FROM_UNIXTIME(?), FROM_UNIXTIME(?))").bind(now + 60).bind(now + 120).execute(&pool).await.unwrap();
    initialize_events(&server.state, true, false).await;
    both_receive(&mut first, &mut second).await; // the announced calendar
    run_event_clock_second(&server.state, now + 59).await;
    first.expect_silence().await;
    run_event_clock_second(&server.state, now + 60).await;
    let on = both_receive(&mut first, &mut second).await;
    assert_eq!((on[0], &on[1..5], on[5]), (1, &4u32.to_le_bytes()[..], 1));
    run_event_clock_second(&server.state, now + 120).await;
    let off = both_receive(&mut first, &mut second).await;
    assert_eq!((off[0], off[5]), (1, 0));

    // The first second of a month rebuilds and announces the calendar.
    run_event_clock_second(&server.state, 1_709_251_200).await;
    let reload = both_receive(&mut first, &mut second).await;
    assert_eq!((reload[0], reload[2]), (0, 1));
}
