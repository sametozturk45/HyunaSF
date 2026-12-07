//! Guild packets against a real MariaDB (run with `tools/test-db.sh`).

mod common;

use hyunasf_db_service::handlers::guild::run_guild_timers_once;
use hyunasf_protocol::generated::common_packets::{
    ChangeGuildMaster, Guild, GuildChangeMemberData, GuildExpUpdate, GuildLadder, GuildLadderPoint, GuildSkillUsableChange, GuildUseSkill,
};
use hyunasf_protocol::generated::db_to_game::{GuildMember, GuildMoneyChange, GuildMoneyWithdraw};
use hyunasf_protocol::generated::game_to_db::{GuildAddMember, GuildMoney, GuildMoneyWithdrawGiveReply};
use hyunasf_protocol::generated::headers::{db_to_game, game_to_db};
use hyunasf_protocol::wire::WireCodec;
use futures::StreamExt;
use sqlx::Row;

use common::{TestPeer, TestServer, game_core_setup, start_server_with_database};

const GUILD: u32 = 950_001;
const FIRST_PLAYER: u32 = 950_101;
const SECOND_PLAYER: u32 = 950_102;

async fn core(server: &TestServer, channel: u8, port: u16) -> TestPeer {
    let mut peer = TestPeer::connect(server).await;
    peer.send_setup(&game_core_setup(channel, port)).await;
    drain(&mut peer).await;
    peer
}

async fn drain(peer: &mut TestPeer) {
    while tokio::time::timeout(std::time::Duration::from_millis(150), peer.framed.next()).await.is_ok() {}
}

/// Receives one frame with `header` on both cores and returns what the first one got.
async fn both_receive<T: WireCodec>(first: &mut TestPeer, second: &mut TestPeer, header: u8) -> T {
    let mut decoded = Vec::new();
    for peer in [first, second] {
        let frame = peer.receive().await;
        assert_eq!(frame.header, header);
        decoded.push(T::decode(&mut &frame.payload[..]).unwrap());
    }
    decoded.remove(0)
}

async fn scalar(pool: &sqlx::MySqlPool, statement: &str) -> i64 {
    sqlx::query(statement).fetch_one(pool).await.unwrap().get::<i64, _>(0)
}

#[tokio::test]
#[ignore = "needs MariaDB: run tools/test-db.sh"]
async fn guild_changes_are_relayed_stored_and_settled() {
    let server = start_server_with_database().await;
    let pool = server.state.pools.player.clone();
    for statement in [
        "DELETE FROM guild_member WHERE guild_id = 950001",
        "DELETE FROM guild WHERE id = 950001",
        "DELETE FROM quest WHERE dwPID IN (950101, 950102) AND szName = 'guild_manage'",
        "DELETE FROM player WHERE id IN (950101, 950102)",
    ] {
        sqlx::query(statement).execute(&pool).await.unwrap();
    }
    sqlx::query("INSERT INTO guild (id, name, level, gold, ladder_point, win, draw, loss, master) VALUES (950001, 'tguild', 3, 1000, 100, 4, 5, 6, 950101)").execute(&pool).await.unwrap();
    for (id, name) in [(950_101u32, "guildfirst"), (950_102, "guildsecond")] {
        sqlx::query("INSERT INTO player (id, account_id, name, level, job) VALUES (?, 950100, ?, 30, 2)").bind(id).bind(name).execute(&pool).await.unwrap();
    }

    let mut first = core(&server, 1, 30501).await;
    let mut second = core(&server, 2, 30503).await;
    for peer in [&mut first, &mut second] {
        drain(peer).await;
    }

    // Creating a guild: every core reloads it and the db learns its statistics.
    first.send(game_to_db::GUILD_CREATE, GUILD.to_le_bytes().to_vec()).await;
    for peer in [&mut first, &mut second] {
        let frame = peer.receive().await;
        assert_eq!((frame.header, u32::decode(&mut &frame.payload[..]).unwrap()), (db_to_game::GUILD_LOAD, GUILD));
    }
    {
        let registry = server.state.guilds.lock().unwrap();
        let stats = registry.get(GUILD).expect("guild loaded");
        assert_eq!((stats.name.as_str(), stats.gold, stats.ladder_point, stats.win, stats.draw, stats.loss, stats.level), ("tguild", 1000, 100, 4, 5, 6, 3));
    }

    // Members: the answer carries character data from the player table.
    for player in [FIRST_PLAYER, SECOND_PLAYER] {
        first.send_packet(game_to_db::GUILD_ADD_MEMBER, 0, &GuildAddMember { pid: player, guild: GUILD, grade: 5 }).await;
        let member: GuildMember = both_receive(&mut first, &mut second, db_to_game::GUILD_ADD_MEMBER).await;
        assert_eq!((member.pid, member.guild, member.grade, member.level, member.job, member.offer), (player, GUILD, 5, 30, 2, 0));
    }
    assert_eq!(scalar(&pool, "SELECT COUNT(*) FROM guild_member WHERE guild_id = 950001").await, 2);

    // Plain relays: grade to everyone, exp and member data to everyone but the sender.
    let grade = Guild { guild: GUILD, info: 7 };
    first.send_packet(game_to_db::GUILD_CHANGE_GRADE, 0, &grade).await;
    assert_eq!(both_receive::<Guild>(&mut first, &mut second, db_to_game::GUILD_CHANGE_GRADE).await, grade);
    first.send_packet(game_to_db::GUILD_EXP_UPDATE, 0, &GuildExpUpdate { guild_id: GUILD, amount: 5 }).await;
    assert_eq!(second.receive().await.header, db_to_game::GUILD_EXP_UPDATE);
    first.send_packet(game_to_db::GUILD_CHANGE_MEMBER_DATA, 0, &GuildChangeMemberData { guild_id: GUILD, pid: FIRST_PLAYER, offer: 9, level: 31, grade: 5 }).await;
    assert_eq!(second.receive().await.header, db_to_game::GUILD_CHANGE_MEMBER_DATA);
    first.expect_silence().await;

    // Ladder points are clamped at zero, stored and announced with the record.
    first.send_packet(game_to_db::GUILD_CHANGE_LADDER_POINT, 0, &GuildLadderPoint { guild: GUILD, change: 50 }).await;
    let ladder: GuildLadder = both_receive(&mut first, &mut second, db_to_game::GUILD_LADDER).await;
    assert_eq!((ladder.ladder_point, ladder.win, ladder.draw, ladder.loss), (150, 4, 5, 6));
    first.send_packet(game_to_db::GUILD_CHANGE_LADDER_POINT, 0, &GuildLadderPoint { guild: GUILD, change: -1000 }).await;
    assert_eq!(both_receive::<GuildLadder>(&mut first, &mut second, db_to_game::GUILD_LADDER).await.ladder_point, 0);
    assert_eq!(scalar(&pool, "SELECT CAST(ladder_point AS SIGNED) FROM guild WHERE id = 950001").await, 0);

    // Gold: a deposit is announced and stored; an oversized withdrawal is silently refused.
    first.send_packet(game_to_db::GUILD_DEPOSIT_MONEY, 0, &GuildMoney { guild: GUILD, gold: 500 }).await;
    assert_eq!(both_receive::<GuildMoneyChange>(&mut first, &mut second, db_to_game::GUILD_MONEY_CHANGE).await.total_gold, 1500);
    assert_eq!(scalar(&pool, "SELECT CAST(gold AS SIGNED) FROM guild WHERE id = 950001").await, 1500);
    first.send_packet(game_to_db::GUILD_WITHDRAW_MONEY, 0, &GuildMoney { guild: GUILD, gold: 2000 }).await;
    first.expect_silence().await;

    // A negative withdrawal is refused outright.
    first.send_packet(game_to_db::GUILD_WITHDRAW_MONEY, 0, &GuildMoney { guild: GUILD, gold: -300 }).await;
    first.expect_silence().await;
    assert_eq!(server.state.guilds.lock().unwrap().get(GUILD).unwrap().gold, 1500);

    // A withdrawal asks only the sender to hand the gold out; a failed hand-out refunds it quietly.
    first.send_packet(game_to_db::GUILD_WITHDRAW_MONEY, 0, &GuildMoney { guild: GUILD, gold: 300 }).await;
    let give = first.receive().await;
    assert_eq!(give.header, db_to_game::GUILD_WITHDRAW_MONEY_GIVE);
    assert_eq!(GuildMoneyWithdraw::decode(&mut &give.payload[..]).unwrap().change_gold, 300);
    first.send_packet(game_to_db::GUILD_WITHDRAW_MONEY_GIVE_REPLY, 0, &GuildMoneyWithdrawGiveReply { guild: GUILD, change_gold: 300, give_success: 0 }).await;
    first.expect_silence().await;
    assert_eq!(server.state.guilds.lock().unwrap().get(GUILD).unwrap().gold, 1500);
    first.send_packet(game_to_db::GUILD_WITHDRAW_MONEY, 0, &GuildMoney { guild: GUILD, gold: 300 }).await;
    first.receive().await;
    first.send_packet(game_to_db::GUILD_WITHDRAW_MONEY_GIVE_REPLY, 0, &GuildMoneyWithdrawGiveReply { guild: GUILD, change_gold: 300, give_success: 1 }).await;
    assert_eq!(both_receive::<GuildMoneyChange>(&mut first, &mut second, db_to_game::GUILD_MONEY_CHANGE).await.total_gold, 1200);

    // Skill cooldown: unusable now, usable again once it ran out.
    first.send_packet(game_to_db::GUILD_USE_SKILL, 0, &GuildUseSkill { guild: GUILD, skill_vnum: 77, cooltime: 1 }).await;
    let change: GuildSkillUsableChange = both_receive(&mut first, &mut second, db_to_game::GUILD_SKILL_USABLE_CHANGE).await;
    assert_eq!((change.skill_vnum, change.usable), (77, 0));
    tokio::time::sleep(std::time::Duration::from_millis(1200)).await;
    run_guild_timers_once(&server.state).await;
    let change: GuildSkillUsableChange = both_receive(&mut first, &mut second, db_to_game::GUILD_SKILL_USABLE_CHANGE).await;
    assert_eq!((change.skill_vnum, change.usable), (77, 1));

    // Master change: acknowledged with zeroed ids, grades swapped in SQL.
    first.send_packet(game_to_db::REQ_CHANGE_GUILD_MASTER, 0, &ChangeGuildMaster { guild_id: GUILD, id_from: FIRST_PLAYER, id_to: SECOND_PLAYER }).await;
    let ack: ChangeGuildMaster = both_receive(&mut first, &mut second, db_to_game::ACK_CHANGE_GUILD_MASTER).await;
    assert_eq!((ack.guild_id, ack.id_from, ack.id_to), (GUILD, 0, 0));
    assert_eq!(scalar(&pool, "SELECT CAST(grade AS SIGNED) FROM guild_member WHERE pid = 950102").await, 1);
    assert_eq!(scalar(&pool, "SELECT CAST(grade AS SIGNED) FROM guild_member WHERE pid = 950101").await, 15);
    assert_eq!(scalar(&pool, "SELECT CAST(master AS SIGNED) FROM guild WHERE id = 950001").await, i64::from(SECOND_PLAYER));

    // Leaving stores the withdraw marker; disbanding cleans up and marks the remaining members.
    let leave = Guild { guild: GUILD, info: FIRST_PLAYER };
    first.send_packet(game_to_db::GUILD_REMOVE_MEMBER, 0, &leave).await;
    assert_eq!(both_receive::<Guild>(&mut first, &mut second, db_to_game::GUILD_REMOVE_MEMBER).await, leave);
    assert_eq!(scalar(&pool, "SELECT COUNT(*) FROM guild_member WHERE pid = 950101").await, 0);
    assert_eq!(scalar(&pool, "SELECT COUNT(*) FROM quest WHERE dwPID = 950101 AND szName = 'guild_manage' AND szState = 'new_withdraw_time'").await, 1);

    first.send_packet(game_to_db::GUILD_DISBAND, 0, &Guild { guild: GUILD, info: 0 }).await;
    assert_eq!(both_receive::<Guild>(&mut first, &mut second, db_to_game::GUILD_DISBAND).await.guild, GUILD);
    assert!(server.state.guilds.lock().unwrap().get(GUILD).is_none(), "a disbanded guild leaves the in-memory table");
    assert_eq!(scalar(&pool, "SELECT COUNT(*) FROM guild WHERE id = 950001").await, 0);
    assert_eq!(scalar(&pool, "SELECT COUNT(*) FROM guild_member WHERE guild_id = 950001").await, 0);
    assert_eq!(scalar(&pool, "SELECT COUNT(*) FROM quest WHERE dwPID = 950102 AND szName = 'guild_manage' AND szState = 'new_disband_time'").await, 1);
}
