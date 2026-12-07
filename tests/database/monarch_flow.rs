//! Monarchy packets against a real MariaDB (run with `tools/test-db.sh`).

mod common;

use futures::StreamExt;
use hyunasf_protocol::generated::common_packets::{ChangeMonarchLord, ChangeMonarchLordACK};
use hyunasf_protocol::generated::headers::{db_to_game, game_to_db};
use hyunasf_protocol::generated::tables::MonarchInfo;
use hyunasf_protocol::wire::{FixedCString, WireCodec};
use sqlx::Row;

use common::{TestPeer, TestServer, game_core_setup, start_server_with_database};

const KING: u32 = 990_001;
const HOPEFUL: u32 = 990_002;
const VOTER: u32 = 990_003;
const HEIR: u32 = 990_004;
const ASKER_HANDLE: u32 = 77;

async fn core(server: &TestServer, channel: u8, port: u16) -> TestPeer {
    let mut peer = TestPeer::connect(server).await;
    peer.send_setup(&game_core_setup(channel, port)).await;
    drain(&mut peer).await;
    peer
}

async fn drain(peer: &mut TestPeer) {
    while tokio::time::timeout(std::time::Duration::from_millis(150), peer.framed.next()).await.is_ok() {}
}

fn name32(name: &str) -> Vec<u8> {
    FixedCString::<32>::from_text(name).to_wire_bytes()
}

fn ints(values: &[i32]) -> Vec<u8> {
    values.iter().flat_map(|value| value.to_le_bytes()).collect()
}

fn read_ints(payload: &[u8]) -> Vec<i32> {
    payload.chunks(4).take(2).map(|chunk| i32::from_le_bytes(chunk.try_into().unwrap())).collect()
}

async fn number(pool: &sqlx::MySqlPool, statement: &str) -> i64 {
    sqlx::query(statement).fetch_one(pool).await.unwrap().get::<i64, _>(0)
}

#[tokio::test]
#[ignore = "needs MariaDB: run tools/test-db.sh"]
async fn monarchs_treasuries_elections_and_the_crown_follow_the_original_rules() {
    let server = start_server_with_database().await;
    let pool = server.state.pools.player.clone();
    for statement in [
        "DELETE FROM monarch",
        "DELETE FROM monarch_candidacy WHERE pid IN (990002)",
        "DELETE FROM monarch_election WHERE pid IN (990003)",
        "DELETE FROM player WHERE id IN (990001, 990002, 990003, 990004)",
        "DELETE FROM player_index WHERE id = 990100",
    ] {
        sqlx::query(statement).execute(&pool).await.unwrap();
    }
    for (id, name, gold) in [(KING, "kingtest", 500), (HEIR, "heirtest", 10)] {
        sqlx::query("INSERT INTO player (id, account_id, name, level, job, gold) VALUES (?, 990100, ?, 50, 1, ?)").bind(id).bind(name).bind(gold).execute(&pool).await.unwrap();
    }
    sqlx::query("INSERT INTO player_index (id, pid1, pid2, empire) VALUES (990100, 990001, 990004, 2)").execute(&pool).await.unwrap();

    let mut asker = core(&server, 1, 30901).await;
    let mut other = core(&server, 2, 30903).await;
    for peer in [&mut asker, &mut other] {
        drain(peer).await;
    }

    // A GM crowns a character: its empire comes from the account, its gold becomes the treasury; the answer goes to everybody.
    asker.send_with_handle(game_to_db::SETMONARCH, ASKER_HANDLE, name32("kingtest")).await;
    for peer in [&mut asker, &mut other] {
        let frame = peer.receive().await;
        assert_eq!((frame.header, frame.handle, read_ints(&frame.payload)[0]), (db_to_game::RMCANDIDACY, ASKER_HANDLE, 1));
    }
    assert_eq!(number(&pool, "SELECT CAST(pid AS SIGNED) FROM monarch WHERE empire = 2").await, i64::from(KING));
    assert_eq!(number(&pool, "SELECT CAST(money AS SIGNED) FROM monarch WHERE empire = 2").await, 500);
    asker.send_with_handle(game_to_db::SETMONARCH, ASKER_HANDLE, name32("nobodyhere")).await;
    assert_eq!(read_ints(&asker.receive().await.payload)[0], 0);
    other.expect_silence().await;

    // Treasury: changes are announced to every core (asker under its handle), refused ones too, but nothing is stored.
    asker.send_with_handle(game_to_db::ADD_MONARCH_MONEY, ASKER_HANDLE, ints(&[2, 300])).await;
    let (own, foreign) = (asker.receive().await, other.receive().await);
    assert_eq!((own.header, own.handle, read_ints(&own.payload)), (db_to_game::ADD_MONARCH_MONEY, ASKER_HANDLE, vec![2, 300]));
    assert_eq!((foreign.handle, read_ints(&foreign.payload)), (0, vec![2, 300]));
    assert_eq!(number(&pool, "SELECT CAST(money AS SIGNED) FROM monarch WHERE empire = 2").await, 800);
    asker.send_with_handle(game_to_db::ADD_MONARCH_MONEY, ASKER_HANDLE, ints(&[2, 2_000_000_000])).await; // over the ceiling
    asker.receive().await;
    other.receive().await;
    assert_eq!(number(&pool, "SELECT CAST(money AS SIGNED) FROM monarch WHERE empire = 2").await, 800);
    asker.send_with_handle(game_to_db::DEC_MONARCH_MONEY, ASKER_HANDLE, ints(&[2, 100])).await;
    asker.receive().await;
    other.receive().await;
    assert_eq!(number(&pool, "SELECT CAST(money AS SIGNED) FROM monarch WHERE empire = 2").await, 700);

    // Taking: only the monarch may; the answer is for the asker alone (0 when refused).
    let take = |pid: u32, money: i32| {
        let mut payload = ints(&[2]);
        payload.extend_from_slice(&pid.to_le_bytes());
        payload.extend_from_slice(&money.to_le_bytes());
        payload
    };
    asker.send_with_handle(game_to_db::TAKE_MONARCH_MONEY, ASKER_HANDLE, take(HEIR, 200)).await;
    assert_eq!(read_ints(&asker.receive().await.payload), vec![2, 0]);
    asker.send_with_handle(game_to_db::TAKE_MONARCH_MONEY, ASKER_HANDLE, take(KING, 200)).await;
    let granted = asker.receive().await;
    assert_eq!((granted.header, read_ints(&granted.payload)), (db_to_game::TAKE_MONARCH_MONEY, vec![2, 200]));
    other.expect_silence().await;
    assert_eq!(number(&pool, "SELECT CAST(money AS SIGNED) FROM monarch WHERE empire = 2").await, 500);

    // Candidacy: announced to everybody, refused twice for the same player, removable by name (GM).
    let candidacy = |pid: u32| {
        let mut payload = pid.to_le_bytes().to_vec();
        payload.extend(name32("dukehopeful"));
        payload
    };
    asker.send_with_handle(game_to_db::CANDIDACY, ASKER_HANDLE, candidacy(HOPEFUL)).await;
    let (own, foreign) = (asker.receive().await, other.receive().await);
    assert_eq!((own.header, own.handle, foreign.handle), (db_to_game::CANDIDACY, ASKER_HANDLE, 0));
    assert_eq!(u32::from_le_bytes(own.payload[..4].try_into().unwrap()), HOPEFUL);
    assert_eq!(number(&pool, "SELECT COUNT(*) FROM monarch_candidacy WHERE pid = 990002").await, 1);
    asker.send_with_handle(game_to_db::CANDIDACY, ASKER_HANDLE, candidacy(HOPEFUL)).await;
    assert_eq!(read_ints(&asker.receive().await.payload)[0], 0);
    other.expect_silence().await;
    asker.send_with_handle(game_to_db::RMCANDIDACY, ASKER_HANDLE, name32("dukehopeful")).await;
    for peer in [&mut asker, &mut other] {
        assert_eq!(read_ints(&peer.receive().await.payload)[0], 1);
    }
    assert_eq!(number(&pool, "SELECT COUNT(*) FROM monarch_candidacy WHERE pid = 990002").await, 0);
    asker.send_with_handle(game_to_db::RMCANDIDACY, ASKER_HANDLE, name32("dukehopeful")).await;
    assert_eq!(read_ints(&asker.receive().await.payload)[0], 0);

    // Voting: once per player.
    asker.send_with_handle(game_to_db::ELECT_MONARCH, ASKER_HANDLE, [HOPEFUL.to_le_bytes(), VOTER.to_le_bytes()].concat()).await;
    assert_eq!(read_ints(&asker.receive().await.payload)[0], 1);
    asker.send_with_handle(game_to_db::ELECT_MONARCH, ASKER_HANDLE, [HOPEFUL.to_le_bytes(), VOTER.to_le_bytes()].concat()).await;
    assert_eq!(read_ints(&asker.receive().await.payload)[0], 0);
    assert_eq!(number(&pool, "SELECT COUNT(*) FROM monarch_election WHERE pid = 990003").await, 1);

    // The crown passes to another character of the same empire; characters of other empires are refused.
    asker.send(game_to_db::CHANGE_MONARCH_LORD, ChangeMonarchLord { empire: 1, pid: HEIR }.to_wire_bytes()).await;
    asker.expect_silence().await;
    asker.send(game_to_db::CHANGE_MONARCH_LORD, ChangeMonarchLord { empire: 2, pid: HEIR }.to_wire_bytes()).await;
    for peer in [&mut asker, &mut other] {
        let ack_frame = peer.receive().await;
        assert_eq!(ack_frame.header, db_to_game::CHANGE_MONARCH_LORD_ACK);
        let ack = ChangeMonarchLordACK::decode(&mut &ack_frame.payload[..]).unwrap();
        assert_eq!((ack.empire, ack.pid, ack.name.to_text_lossy().as_str()), (2, HEIR, "heirtest"));
        let info_frame = peer.receive().await;
        assert_eq!(info_frame.header, db_to_game::UPDATE_MONARCH_INFO);
        let info = MonarchInfo::decode(&mut &info_frame.payload[..]).unwrap();
        assert_eq!((info.pid[2], info.name[2].to_text_lossy().as_str()), (HEIR, "heirtest"));
    }
    assert_eq!(number(&pool, "SELECT CAST(pid AS SIGNED) FROM monarch WHERE empire = 2").await, i64::from(HEIR));

    // A GM dethrones the monarch by name; the answer goes to everybody, and a second attempt fails.
    asker.send_with_handle(game_to_db::RMMONARCH, ASKER_HANDLE, name32("heirtest")).await;
    for peer in [&mut asker, &mut other] {
        let frame = peer.receive().await;
        assert_eq!((frame.header, read_ints(&frame.payload)[0]), (db_to_game::RMMONARCH, 1));
    }
    assert_eq!(number(&pool, "SELECT COUNT(*) FROM monarch WHERE empire = 2").await, 0);
    assert_eq!(server.state.monarchy.lock().unwrap().info().pid[2], 0);
    asker.send_with_handle(game_to_db::RMMONARCH, ASKER_HANDLE, name32("heirtest")).await;
    assert_eq!(read_ints(&asker.receive().await.payload)[0], 0);

    // The vote tally request has no effect.
    asker.send(game_to_db::COME_TO_VOTE, vec![]).await;
    asker.expect_silence().await;
}
