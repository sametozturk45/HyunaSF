//! Guild war flow against a real MariaDB (run with `tools/test-db.sh`): declarations, scores, settlement
//! of a won war and a drawn war, and the replay to a core that registers while a war is running.

mod common;

use futures::StreamExt;
use hyunasf_db_service::guild_war::WarSpec;
use hyunasf_db_service::handlers::guild_war::run_war_timers_once;
use hyunasf_protocol::generated::common_packets::{GuildLadder, GuildWar, GuildWarScore};
use hyunasf_protocol::generated::constants::{
    GUILD_WAR_END, GUILD_WAR_ON_WAR, GUILD_WAR_OVER, GUILD_WAR_REFUSE, GUILD_WAR_SEND_DECLARE,
};
use hyunasf_protocol::generated::headers::{db_to_game, game_to_db};
use hyunasf_protocol::wire::WireCodec;
use sqlx::Row;

use common::{TestPeer, TestServer, game_core_setup, start_server_with_war_replay};

const WINNER: u32 = 960_001;
const LOSER: u32 = 960_002;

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

fn war_packet(kind: u8, war: u32) -> GuildWar {
    GuildWar { kind, war: war as u8, guild_from: WINNER, guild_to: LOSER, war_price: 0, initial_score: 0, max_player: 12, max_score: 80 }
}

async fn record(pool: &sqlx::MySqlPool, guild: u32) -> (i64, i64, i64, i64) {
    let row = sqlx::query("SELECT CAST(win AS SIGNED), CAST(`draw` AS SIGNED), CAST(loss AS SIGNED), CAST(ladder_point AS SIGNED) FROM guild WHERE id = ?")
        .bind(guild)
        .fetch_one(pool)
        .await
        .unwrap();
    (row.get(0), row.get(1), row.get(2), row.get(3))
}

#[tokio::test]
#[ignore = "needs MariaDB: run tools/test-db.sh"]
async fn wars_are_mirrored_scored_settled_and_replayed() {
    let server = start_server_with_war_replay().await;
    let pool = server.state.pools.player.clone();
    sqlx::query("DELETE FROM guild WHERE id IN (960001, 960002)").execute(&pool).await.unwrap();
    for (id, name, ladder) in [(WINNER, "warwinner", 1000), (LOSER, "warloser", 2000)] {
        sqlx::query("INSERT INTO guild (id, name, level, gold, ladder_point) VALUES (?, ?, 1, 0, ?)").bind(id).bind(name).bind(ladder).execute(&pool).await.unwrap();
    }
    let mut first = core(&server, 1, 30601).await;
    let mut second = core(&server, 2, 30603).await;
    for peer in [&mut first, &mut second] {
        drain(peer).await;
    }
    first.send(game_to_db::GUILD_CREATE, WINNER.to_le_bytes().to_vec()).await;
    for peer in [&mut first, &mut second] {
        peer.receive().await;
    }
    first.send(game_to_db::GUILD_CREATE, LOSER.to_le_bytes().to_vec()).await;
    for peer in [&mut first, &mut second] {
        peer.receive().await;
    }

    // A declaration is relayed to everybody, kept, and removed again by a refusal.
    let declare = war_packet(1, GUILD_WAR_SEND_DECLARE);
    first.send_packet(game_to_db::GUILD_WAR, 0, &declare).await;
    assert_eq!(both_receive::<GuildWar>(&mut first, &mut second, db_to_game::GUILD_WAR).await, declare);
    assert_eq!(server.state.war_board.lock().unwrap().declarations().len(), 1);
    let refuse = war_packet(1, GUILD_WAR_REFUSE);
    first.send_packet(game_to_db::GUILD_WAR, 0, &refuse).await;
    both_receive::<GuildWar>(&mut first, &mut second, db_to_game::GUILD_WAR).await;
    assert!(server.state.war_board.lock().unwrap().declarations().is_empty());

    // The war starts; a core registering now gets it replayed (in the order of the declaration).
    first.send_packet(game_to_db::GUILD_WAR, 0, &war_packet(1, GUILD_WAR_ON_WAR)).await;
    both_receive::<GuildWar>(&mut first, &mut second, db_to_game::GUILD_WAR).await;
    let mut late = TestPeer::connect(&server).await;
    late.send_setup(&game_core_setup(1, 30607)).await;
    let mut replayed = Vec::new();
    while let Ok(Some(Ok(frame))) = tokio::time::timeout(std::time::Duration::from_millis(300), late.framed.next()).await {
        if frame.header == db_to_game::GUILD_WAR {
            replayed.push(GuildWar::decode(&mut &frame.payload[..]).unwrap());
        }
    }
    assert_eq!(replayed.len(), 1);
    let mut pair = [replayed[0].guild_from, replayed[0].guild_to];
    pair.sort_unstable();
    assert_eq!((pair, u32::from(replayed[0].war), replayed[0].max_player), ([WINNER, LOSER], GUILD_WAR_ON_WAR, 12));
    drain(&mut first).await;
    drain(&mut second).await;

    // Scores: the gaining side's numbers are announced to everybody.
    first.send_packet(game_to_db::GUILD_WAR_SCORE, 0, &GuildWarScore { guild_gain_point: WINNER, guild_opponent: LOSER, score: 5, bet_score: 0 }).await;
    let score: GuildWarScore = both_receive(&mut first, &mut second, db_to_game::GUILD_WAR_SCORE).await;
    assert_eq!((score.guild_gain_point, score.score), (WINNER, 5));
    first.send_packet(game_to_db::GUILD_WAR_SCORE, 0, &GuildWarScore { guild_gain_point: LOSER, guild_opponent: WINNER, score: 2, bet_score: 0 }).await;
    both_receive::<GuildWarScore>(&mut first, &mut second, db_to_game::GUILD_WAR_SCORE).await;
    drain(&mut late).await;

    // The war time runs out: the higher score wins. Winner gains 5 % and loser loses 7 % of the loser's 2000 points.
    // (Restart the war as one that began long ago so that it is due now, then give it the same scores.)
    {
        let mut board = server.state.war_board.lock().unwrap();
        board.start_war(WarSpec { kind: 0, guilds: [WINNER, LOSER], reservation: None, max_player: 12, max_score: 80 }, 0);
        board.update_score(WINNER, LOSER, 5, 0);
        board.update_score(LOSER, WINNER, 2, 0);
    }
    run_war_timers_once(&server.state).await;

    // Ladder announcements for both guilds, then the end of the war.
    let mut ladders = Vec::new();
    for _ in 0..2 {
        ladders.push(both_receive::<GuildLadder>(&mut first, &mut second, db_to_game::GUILD_LADDER).await);
    }
    assert_eq!(ladders.iter().find(|ladder| ladder.guild == WINNER).unwrap().ladder_point, 1000 + 100);
    assert_eq!(ladders.iter().find(|ladder| ladder.guild == LOSER).unwrap().ladder_point, 2000 - 140);
    let ended: GuildWar = both_receive(&mut first, &mut second, db_to_game::GUILD_WAR).await;
    assert_eq!((u32::from(ended.war), ended.kind), (GUILD_WAR_END, 0));
    assert_eq!(record(&pool, WINNER).await, (1, 0, 0, 1100));
    assert_eq!(record(&pool, LOSER).await, (0, 0, 1, 1860));
    assert!(server.state.war_board.lock().unwrap().war(WINNER, LOSER).is_none());

    // A rematch right away: a core reports "over, draw" (kind 1 means draw for this packet): both guilds draw.
    first.send_packet(game_to_db::GUILD_WAR, 0, &war_packet(1, GUILD_WAR_ON_WAR)).await;
    both_receive::<GuildWar>(&mut first, &mut second, db_to_game::GUILD_WAR).await;
    first.send_packet(game_to_db::GUILD_WAR, 0, &war_packet(1, GUILD_WAR_OVER)).await;
    for _ in 0..2 {
        both_receive::<GuildLadder>(&mut first, &mut second, db_to_game::GUILD_LADDER).await;
    }
    let over: GuildWar = both_receive(&mut first, &mut second, db_to_game::GUILD_WAR).await;
    assert_eq!(u32::from(over.war), GUILD_WAR_OVER);
    assert_eq!(record(&pool, WINNER).await, (1, 1, 0, 1100));
    assert_eq!(record(&pool, LOSER).await, (0, 1, 1, 1860));

    // A forced end (without a war) changes nothing and is not relayed.
    first.send_packet(game_to_db::GUILD_WAR, 0, &war_packet(0, GUILD_WAR_END)).await;
    first.expect_silence().await;
}
