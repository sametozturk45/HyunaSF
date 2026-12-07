//! Reserved guild wars against a real MariaDB (run with `tools/test-db.sh`): rating, bets, countdown, hand-over to
//! a war, settlement with winnings, refunds, and the boot cleanup.

mod common;

use futures::StreamExt;
use hyunasf_db_service::handlers::guild_reservation::boot_reservations;
use hyunasf_db_service::handlers::guild_war::run_war_timers_once;
use hyunasf_protocol::generated::common_packets::{GuildWar, GuildWarScore};
use hyunasf_protocol::generated::constants::{GUILD_WAR_ON_WAR, GUILD_WAR_OVER, GUILD_WAR_RESERVE, GUILD_WAR_WAIT_START};
use hyunasf_protocol::generated::db_to_game::GuildMoneyChange;
use hyunasf_protocol::generated::game_to_db::GuildWarBet;
use hyunasf_protocol::generated::headers::{db_to_game, game_to_db};
use hyunasf_protocol::generated::tables::GuildWarReserve;
use hyunasf_protocol::wire::{FixedCString, WireCodec};
use sqlx::Row;

use common::{TestPeer, TestServer, game_core_setup, start_server_with_war_replay};

const WEAK: u32 = 970_011;
const STRONG: u32 = 970_012;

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

fn bet(war_id: u32, login: &str, gold: u32, guild: u32) -> GuildWarBet {
    GuildWarBet { war_id, login: FixedCString::from_text(login), gold, guild }
}

async fn awards(pool: &sqlx::MySqlPool, login: &str) -> Vec<i64> {
    sqlx::query_scalar("SELECT CAST(socket0 AS SIGNED) FROM item_award WHERE login = ? ORDER BY id").bind(login).fetch_all(pool).await.unwrap()
}

#[tokio::test]
#[ignore = "needs MariaDB: run tools/test-db.sh"]
async fn a_reserved_war_is_rated_bet_on_started_and_settled() {
    let server = start_server_with_war_replay().await;
    let pool = server.state.pools.player.clone();
    for statement in [
        "DELETE FROM guild_war_bet WHERE war_id IN (SELECT id FROM guild_war_reservation WHERE guild1 = 970011)",
        "DELETE FROM guild_war_reservation WHERE guild1 = 970011",
        "DELETE FROM guild WHERE id IN (970011, 970012)",
        "DELETE FROM item_award WHERE login LIKE 'resbet%'",
    ] {
        sqlx::query(statement).execute(&pool).await.unwrap();
    }
    for (id, name, level) in [(WEAK, "weakguild", 1), (STRONG, "strongguild", 3)] {
        sqlx::query("INSERT INTO guild (id, name, level, gold, ladder_point) VALUES (?, ?, ?, 5000, 100)").bind(id).bind(name).bind(level).execute(&pool).await.unwrap();
    }
    let mut first = core(&server, 1, 30701).await;
    let mut second = core(&server, 2, 30703).await;
    // The second core's setup was announced to the first one.
    for peer in [&mut first, &mut second] {
        drain(peer).await;
    }
    for guild in [WEAK, STRONG] {
        first.send(game_to_db::GUILD_CREATE, guild.to_le_bytes().to_vec()).await;
        for peer in [&mut first, &mut second] {
            peer.receive().await;
        }
    }

    // Reserving: both guilds pay 1000, the odds are rated, the reservation is announced, then the answer.
    let request = GuildWar { kind: 1, war: GUILD_WAR_RESERVE as u8, guild_from: STRONG, guild_to: WEAK, war_price: 1000, initial_score: 0, max_player: 12, max_score: 80 };
    first.send_packet(game_to_db::GUILD_WAR, 0, &request).await;
    for _ in 0..2 {
        let money: GuildMoneyChange = both_receive(&mut first, &mut second, db_to_game::GUILD_MONEY_CHANGE).await;
        assert_eq!(money.total_gold, 4000);
    }
    let reservation: GuildWarReserve = both_receive(&mut first, &mut second, db_to_game::GUILD_WAR_RESERVE_ADD).await;
    // Guilds are stored in id order; strength = level points + rank points (no rank yet = 500) with no members.
    assert_eq!((reservation.guild_from, reservation.guild_to), (WEAK, STRONG));
    assert_eq!((reservation.power_from, reservation.power_to, reservation.handicap), (500 + 500, 2000 + 500, 750));
    let answer: GuildWar = both_receive(&mut first, &mut second, db_to_game::GUILD_WAR).await;
    assert_eq!(u32::from(answer.war), GUILD_WAR_RESERVE);
    let id = reservation.id;
    let stored: (i64, i64) = {
        let row = sqlx::query("SELECT CAST(power1 AS SIGNED), CAST(handicap AS SIGNED) FROM guild_war_reservation WHERE id = ?").bind(id).fetch_one(&pool).await.unwrap();
        (row.get(0), row.get(1))
    };
    assert_eq!(stored, (1000, 750));

    // Bets: accepted ones are announced with the new totals; refused ones come back as awards.
    first.send_packet(game_to_db::GUILD_WAR_BET, 0, &bet(id, "resbetamy", 300, WEAK)).await;
    assert_eq!(both_receive::<GuildWarReserve>(&mut first, &mut second, db_to_game::GUILD_WAR_RESERVE_ADD).await.bet_from, 300);
    assert_eq!(both_receive::<GuildWarBet>(&mut first, &mut second, db_to_game::GUILD_WAR_BET).await.gold, 300);
    first.send_packet(game_to_db::GUILD_WAR_BET, 0, &bet(id, "resbetbob", 100, STRONG)).await;
    assert_eq!(both_receive::<GuildWarReserve>(&mut first, &mut second, db_to_game::GUILD_WAR_RESERVE_ADD).await.bet_to, 100);
    both_receive::<GuildWarBet>(&mut first, &mut second, db_to_game::GUILD_WAR_BET).await;
    first.send_packet(game_to_db::GUILD_WAR_BET, 0, &bet(id, "resbetamy", 55, STRONG)).await; // second bet of the same login
    first.send_packet(game_to_db::GUILD_WAR_BET, 0, &bet(id, "resbetcat", 66, 424_242)).await; // guild not at war
    first.send_packet(game_to_db::GUILD_WAR_BET, 0, &bet(id + 1_000_000, "resbetdan", 77, WEAK)).await; // unknown reservation
    first.expect_silence().await;
    assert_eq!(awards(&pool, "resbetamy").await, vec![55]);
    assert_eq!(awards(&pool, "resbetcat").await, vec![66]);
    assert_eq!(awards(&pool, "resbetdan").await, vec![77]);

    // A core registering now is told about the reservation and its bets.
    let mut late = TestPeer::connect(&server).await;
    late.send_setup(&game_core_setup(1, 30707)).await;
    let mut headers = Vec::new();
    while let Ok(Some(Ok(frame))) = tokio::time::timeout(std::time::Duration::from_millis(300), late.framed.next()).await {
        headers.push(frame.header);
    }
    for expected in [db_to_game::GUILD_WAR, db_to_game::GUILD_WAR_RESERVE_ADD, db_to_game::GUILD_WAR_BET] {
        assert!(headers.contains(&expected), "replay lacks {expected}");
    }
    assert_eq!(headers.iter().filter(|header| **header == db_to_game::GUILD_WAR_BET).count(), 2);
    // The late core's setup was announced to the others (map locations); those frames are not part of this flow.
    drain(&mut first).await;
    drain(&mut second).await;

    // Countdown: a notice per minute inside the 30 minute window.
    let now = u32::try_from(std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_secs()).unwrap();
    server.state.war_reservations.lock().unwrap().get_mut(id).unwrap().data.time = now + 90;
    run_war_timers_once(&server.state).await;
    let notice = both_receive::<NoticeText>(&mut first, &mut second, db_to_game::NOTICE).await;
    assert_eq!(notice.0, "The war between weakguild and strongguild will start after 2 minutes!");
    run_war_timers_once(&server.state).await;
    first.expect_silence().await; // same minute: no second notice

    // Due: the reservation is withdrawn and a war is announced to start shortly.
    server.state.war_reservations.lock().unwrap().get_mut(id).unwrap().data.time = now;
    run_war_timers_once(&server.state).await;
    let deleted = first.receive().await;
    assert_eq!((deleted.header, u32::decode(&mut &deleted.payload[..]).unwrap()), (db_to_game::GUILD_WAR_RESERVE_DEL, id));
    second.receive().await;
    let waiting: GuildWar = both_receive(&mut first, &mut second, db_to_game::GUILD_WAR).await;
    assert_eq!((u32::from(waiting.war), waiting.war_price), (GUILD_WAR_WAIT_START, 1000));
    let started: i64 = sqlx::query_scalar("SELECT CAST(started AS SIGNED) FROM guild_war_reservation WHERE id = ?").bind(id).fetch_one(&pool).await.unwrap();
    assert_eq!(started, 1);

    // After the waiting time the war begins.
    tokio::time::sleep(std::time::Duration::from_millis(5200)).await;
    run_war_timers_once(&server.state).await;
    let on_war: GuildWar = both_receive(&mut first, &mut second, db_to_game::GUILD_WAR).await;
    assert_eq!(u32::from(on_war.war), GUILD_WAR_ON_WAR);

    // Bet scores decide the bets: weak side 7, strong side 3. The strong side is favoured (handicap 750),
    // so the weak side wins the bets. Pot 400, weak bettors' stake 300: amy gets 90 % of 400.
    first.send_packet(game_to_db::GUILD_WAR_SCORE, 0, &GuildWarScore { guild_gain_point: WEAK, guild_opponent: STRONG, score: 0, bet_score: 7 }).await;
    both_receive::<GuildWarScore>(&mut first, &mut second, db_to_game::GUILD_WAR_SCORE).await;
    first.send_packet(game_to_db::GUILD_WAR_SCORE, 0, &GuildWarScore { guild_gain_point: STRONG, guild_opponent: WEAK, score: 0, bet_score: 3 }).await;
    both_receive::<GuildWarScore>(&mut first, &mut second, db_to_game::GUILD_WAR_SCORE).await;
    let over = GuildWar { kind: 0, war: GUILD_WAR_OVER as u8, guild_from: WEAK, guild_to: STRONG, war_price: 0, initial_score: 0, max_player: 12, max_score: 80 };
    first.send_packet(game_to_db::GUILD_WAR, 0, &over).await;
    for _ in 0..3 {
        // two ladder updates and the relayed OVER packet
        first.receive().await;
        second.receive().await;
    }
    assert_eq!(awards(&pool, "resbetamy").await, vec![55, 360]);
    assert_eq!(awards(&pool, "resbetbob").await, Vec::<i64>::new(), "bettors of the losing side get nothing");
    let result = sqlx::query("SELECT CAST(winner AS SIGNED), CAST(result1 AS SIGNED), CAST(result2 AS SIGNED) FROM guild_war_reservation WHERE id = ?").bind(id).fetch_one(&pool).await.unwrap();
    assert_eq!((result.get::<i64, _>(0), result.get::<i64, _>(1), result.get::<i64, _>(2)), (i64::from(WEAK), 7, 3));
    assert!(server.state.war_reservations.lock().unwrap().get(id).is_none());

    // Boot cleanup: an overdue waiting reservation is drawn and refunded, a future one is kept.
    sqlx::query("INSERT INTO guild_war_reservation (guild1, guild2, time, type, warprice, started) VALUES (970011, 970012, DATE_SUB(NOW(), INTERVAL 1 HOUR), 1, 0, 0)").execute(&pool).await.unwrap();
    let overdue: i64 = sqlx::query_scalar("SELECT CAST(MAX(id) AS SIGNED) FROM guild_war_reservation").fetch_one(&pool).await.unwrap();
    sqlx::query("INSERT INTO guild_war_bet (war_id, login, gold, guild) VALUES (?, 'resbetold', 250, 970011)").bind(overdue).execute(&pool).await.unwrap();
    sqlx::query("INSERT INTO guild_war_reservation (guild1, guild2, time, type, warprice, started) VALUES (970011, 970012, DATE_ADD(NOW(), INTERVAL 2 HOUR), 1, 0, 0)").execute(&pool).await.unwrap();
    let future: i64 = sqlx::query_scalar("SELECT CAST(MAX(id) AS SIGNED) FROM guild_war_reservation").fetch_one(&pool).await.unwrap();
    boot_reservations(&server.state).await.unwrap();
    assert_eq!(awards(&pool, "resbetold").await, vec![250]);
    let drawn: (i64, i64) = {
        let row = sqlx::query("SELECT CAST(started AS SIGNED), CAST(winner AS SIGNED) FROM guild_war_reservation WHERE id = ?").bind(overdue).fetch_one(&pool).await.unwrap();
        (row.get(0), row.get(1))
    };
    assert_eq!(drawn, (1, 0));
    {
        let book = server.state.war_reservations.lock().unwrap();
        assert!(book.get(future as u32).is_some() && book.get(overdue as u32).is_none());
    }
    // Clean up the rows this run added so later runs start fresh.
    sqlx::query("DELETE FROM guild_war_reservation WHERE id IN (?, ?)").bind(overdue).bind(future).execute(&pool).await.unwrap();
}

/// `DG_NOTICE` payload: a NUL terminated text.
struct NoticeText(String);

impl WireCodec for NoticeText {
    const WIRE_SIZE: usize = 0;

    fn encode(&self, output: &mut impl bytes::BufMut) {
        output.put_slice(self.0.as_bytes());
        output.put_u8(0);
    }

    fn decode(input: &mut impl bytes::Buf) -> Result<Self, hyunasf_protocol::wire::WireError> {
        let bytes = input.copy_to_bytes(input.remaining());
        let end = bytes.iter().position(|byte| *byte == 0).unwrap_or(bytes.len());
        Ok(Self(String::from_utf8_lossy(&bytes[..end]).into_owned()))
    }
}
