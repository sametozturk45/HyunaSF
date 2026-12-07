//! Guild packets (`GD_GUILD_*`): the game cores keep the guilds themselves; the db relays changes between
//! cores, maintains the statistics it needs (ladder, gold, skill cooldowns) and cleans up after disbands.

use std::sync::Arc;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use bytes::Bytes;
use futures::future::BoxFuture;
use hyunasf_protocol::db_frame::DbFrame;
use hyunasf_protocol::generated::common_packets::{
    ChangeGuildMaster, Guild, GuildChangeMemberData, GuildExpUpdate, GuildLadder, GuildLadderPoint, GuildSkillUpdate, GuildSkillUsableChange, GuildUseSkill,
};
use hyunasf_protocol::generated::db_to_game::{GuildMember, GuildMoneyChange, GuildMoneyWithdraw};
use hyunasf_protocol::generated::game_to_db::{GuildAddMember, GuildMoney, GuildMoneyWithdrawGiveReply};
use hyunasf_protocol::generated::headers::{db_to_game, game_to_db};
use hyunasf_protocol::wire::{FixedCString, WireCodec};
use tokio::sync::watch;
use tracing::{debug, error, info, warn};

use crate::dispatch::{FrameHandler, HandlerContext, HandlerError, HandlerRegistry};
use crate::guild::{GUILD_RANK_MAX_NUM, WithdrawDecision};
use crate::peer::PeerId;
use crate::state::DbState;

/// How often the skill cooldown queue is checked (the original did it every heartbeat).
const TIMER_INTERVAL: Duration = Duration::from_secs(1);

pub(crate) fn unix_now() -> i64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |elapsed| i64::try_from(elapsed.as_secs()).unwrap_or(i64::MAX))
}

/// Sends a packet to every set-up core (`except` skips one).
pub(crate) fn broadcast(state: &DbState, header: u8, packet: &impl WireCodec, except: Option<PeerId>) {
    state.peers.forward(header, &Bytes::from(packet.to_wire_bytes()), except, 0);
}

/// Boot: reads every guild's statistics and the ladder ranking (original `CGuildManager::Initialize`).
pub async fn initialize_guilds(state: &DbState) -> Result<(), sqlx::Error> {
    let guilds = state.guild_store.load_all().await?;
    info!(count = guilds.len(), "guild statistics loaded");
    {
        let mut registry = state.guilds.lock().expect("guilds poisoned");
        for (id, stats) in guilds {
            registry.set_loaded(id, stats);
        }
    }
    refresh_ranking(state).await;
    Ok(())
}

/// Re-reads the ladder ranking (original `QueryRanking`, also run after every war).
pub async fn refresh_ranking(state: &DbState) {
    match state.guild_store.top_guilds(GUILD_RANK_MAX_NUM as u32).await {
        Ok(top) => state.guilds.lock().expect("guilds poisoned").set_ranking(&top),
        Err(error) => warn!(%error, "reading the guild ranking failed"),
    }
}

/// Sends `DG_GUILD_SKILL_USABLE_CHANGE` to every core.
pub(crate) fn announce_skill_usable(state: &DbState, guild: u32, skill_vnum: u32, usable: bool) {
    broadcast(state, db_to_game::GUILD_SKILL_USABLE_CHANGE, &GuildSkillUsableChange { guild, skill_vnum, usable: u8::from(usable) }, None);
}

/// Stores a new gold total and tells every core (original `MoneyChange`).
pub(crate) async fn announce_money_change(state: &DbState, guild: u32, total_gold: i32) {
    // The original queued the write asynchronously right after the broadcast; writing first keeps SQL and cores in step.
    if let Err(error) = state.guild_store.save_gold(guild, total_gold).await {
        error!(guild, %error, "saving the guild gold failed");
    }
    broadcast(state, db_to_game::GUILD_MONEY_CHANGE, &GuildMoneyChange { guild, total_gold }, None);
}

/// Applies a ladder change, stores it and announces the numbers (original `ChangeLadderPoint`).
pub(crate) async fn change_ladder_point(state: &DbState, guild: u32, change: i32) {
    let snapshot = state.guilds.lock().expect("guilds poisoned").change_ladder_point(guild, change);
    let Some(snapshot) = snapshot else { return };
    if let Err(error) = state.guild_store.save_ladder_point(guild, snapshot.ladder_point).await {
        error!(guild, %error, "saving the ladder point failed");
    }
    debug!(guild, ladder_point = snapshot.ladder_point, "ladder point changed");
    let packet = GuildLadder { guild, ladder_point: snapshot.ladder_point, win: snapshot.win, draw: snapshot.draw, loss: snapshot.loss };
    broadcast(state, db_to_game::GUILD_LADDER, &packet, None);
}

/// Gold added to a guild's treasury (used by deposits and war prizes).
pub(crate) async fn deposit_gold(state: &DbState, guild: u32, gold: i32) {
    if gold > 0 && state.guilds.lock().expect("guilds poisoned").get(guild).is_none() {
        error!(guild, "No guild by id");
        return;
    }
    let total = state.guilds.lock().expect("guilds poisoned").deposit(guild, gold);
    if let Some(total) = total {
        debug!(guild, gold, total, "guild deposit");
        announce_money_change(state, guild, total).await;
    }
}

/// `GD_GUILD_CREATE` (`u32 guild id`): every core reloads the guild; the db reads its statistics.
pub struct GuildCreateHandler;

impl FrameHandler for GuildCreateHandler {
    fn handle<'a>(&'a self, context: &'a HandlerContext, frame: DbFrame) -> BoxFuture<'a, Result<(), HandlerError>> {
        Box::pin(async move {
            let guild = u32::decode(&mut &frame.payload[..])?;
            let state = &context.state;
            // The original forwarded first and read afterwards, but it never yielded in between; reading first keeps
            // the statistics available by the time a core reacts to the announcement.
            match state.guild_store.load_one(guild).await {
                Ok(Some((id, stats))) => state.guilds.lock().expect("guilds poisoned").set_loaded(id, stats),
                Ok(None) => {}
                Err(error) => error!(guild, %error, "loading the new guild failed"),
            }
            state.peers.forward(db_to_game::GUILD_LOAD, &Bytes::from(guild.to_le_bytes().to_vec()), None, 0);
            Ok(())
        })
    }
}

/// `GD_GUILD_ADD_MEMBER`: inserts the membership and announces the member (with its character data) to every core.
pub struct GuildAddMemberHandler;

impl FrameHandler for GuildAddMemberHandler {
    fn handle<'a>(&'a self, context: &'a HandlerContext, frame: DbFrame) -> BoxFuture<'a, Result<(), HandlerError>> {
        Box::pin(async move {
            let request = GuildAddMember::decode(&mut &frame.payload[..])?;
            let state = &context.state;
            state.guilds.lock().expect("guilds poisoned").touch(request.guild);
            if let Err(error) = state.guild_store.insert_member(request.pid, request.guild, request.grade).await {
                // The original did not look at the insert result; the select below decides.
                warn!(guild = request.guild, player_id = request.pid, %error, "inserting the guild member failed");
            }
            let member = match state.guild_store.find_member(request.guild, request.pid).await {
                Ok(Some(member)) => member,
                Ok(None) => {
                    error!(guild = request.guild, player_id = request.pid, "Query failed when getting guild member data");
                    return Ok(());
                }
                Err(error) => {
                    error!(guild = request.guild, player_id = request.pid, %error, "reading the guild member failed");
                    return Ok(());
                }
            };
            let packet = GuildMember {
                pid: member.player_id,
                guild: request.guild,
                grade: member.grade,
                is_general: member.is_general,
                job: member.job,
                level: member.level,
                offer: member.offer,
                name: FixedCString::from_bytes(&member.name),
            };
            broadcast(state, db_to_game::GUILD_ADD_MEMBER, &packet, None);
            Ok(())
        })
    }
}

/// `GD_GUILD_REMOVE_MEMBER` (`guild`, `info` = player id): removes the membership and remembers when it ended.
pub struct GuildRemoveMemberHandler;

impl FrameHandler for GuildRemoveMemberHandler {
    fn handle<'a>(&'a self, context: &'a HandlerContext, frame: DbFrame) -> BoxFuture<'a, Result<(), HandlerError>> {
        Box::pin(async move {
            let request = Guild::decode(&mut &frame.payload[..])?;
            let now = u32::try_from(unix_now()).unwrap_or(u32::MAX);
            if let Err(error) = context.state.guild_store.remove_member(request.info, request.guild, now).await {
                error!(guild = request.guild, player_id = request.info, %error, "removing the guild member failed");
            }
            broadcast(&context.state, db_to_game::GUILD_REMOVE_MEMBER, &request, None);
            Ok(())
        })
    }
}

/// `GD_GUILD_DISBAND`: deletes everything the guild owns and tells every core.
pub struct GuildDisbandHandler;

impl FrameHandler for GuildDisbandHandler {
    fn handle<'a>(&'a self, context: &'a HandlerContext, frame: DbFrame) -> BoxFuture<'a, Result<(), HandlerError>> {
        Box::pin(async move {
            let request = Guild::decode(&mut &frame.payload[..])?;
            let now = u32::try_from(unix_now()).unwrap_or(u32::MAX);
            if let Err(error) = context.state.guild_store.disband(request.guild, now).await {
                error!(guild = request.guild, %error, "disbanding the guild failed");
            }
            // A disbanded guild must not linger in the statistics, ranking or cooldown queue.
            context.state.guilds.lock().expect("guilds poisoned").remove(request.guild);
            broadcast(&context.state, db_to_game::GUILD_DISBAND, &request, None);
            Ok(())
        })
    }
}

/// Defines a handler that only relays its (typed) packet: to everyone, or to everyone but the sender.
macro_rules! relay_handler {
    ($handler:ident, $packet:ty, $header:expr, exclude_sender = $exclude:expr) => {
        pub struct $handler;

        impl FrameHandler for $handler {
            fn handle<'a>(&'a self, context: &'a HandlerContext, frame: DbFrame) -> BoxFuture<'a, Result<(), HandlerError>> {
                Box::pin(async move {
                    let packet = <$packet>::decode(&mut &frame.payload[..])?;
                    let except = if $exclude { Some(context.peer.id()) } else { None };
                    broadcast(&context.state, $header, &packet, except);
                    Ok(())
                })
            }
        }
    };
}

relay_handler!(GuildChangeGradeHandler, Guild, db_to_game::GUILD_CHANGE_GRADE, exclude_sender = false);
relay_handler!(GuildSkillUpdateHandler, GuildSkillUpdate, db_to_game::GUILD_SKILL_UPDATE, exclude_sender = false);
relay_handler!(GuildExpUpdateHandler, GuildExpUpdate, db_to_game::GUILD_EXP_UPDATE, exclude_sender = true);
relay_handler!(GuildChangeMemberDataHandler, GuildChangeMemberData, db_to_game::GUILD_CHANGE_MEMBER_DATA, exclude_sender = true);

/// `GD_GUILD_CHANGE_LADDER_POINT`.
pub struct GuildChangeLadderPointHandler;

impl FrameHandler for GuildChangeLadderPointHandler {
    fn handle<'a>(&'a self, context: &'a HandlerContext, frame: DbFrame) -> BoxFuture<'a, Result<(), HandlerError>> {
        Box::pin(async move {
            let request = GuildLadderPoint::decode(&mut &frame.payload[..])?;
            change_ladder_point(&context.state, request.guild, request.change).await;
            Ok(())
        })
    }
}

/// `GD_GUILD_USE_SKILL`: starts the cooldown and tells every core the skill is unusable for now.
pub struct GuildUseSkillHandler;

impl FrameHandler for GuildUseSkillHandler {
    fn handle<'a>(&'a self, context: &'a HandlerContext, frame: DbFrame) -> BoxFuture<'a, Result<(), HandlerError>> {
        Box::pin(async move {
            let request = GuildUseSkill::decode(&mut &frame.payload[..])?;
            let state = &context.state;
            state.guilds.lock().expect("guilds poisoned").start_skill_cooldown(unix_now(), request.cooltime, request.guild, request.skill_vnum);
            announce_skill_usable(state, request.guild, request.skill_vnum, false);
            Ok(())
        })
    }
}

/// `GD_GUILD_DEPOSIT_MONEY`.
pub struct GuildDepositMoneyHandler;

impl FrameHandler for GuildDepositMoneyHandler {
    fn handle<'a>(&'a self, context: &'a HandlerContext, frame: DbFrame) -> BoxFuture<'a, Result<(), HandlerError>> {
        Box::pin(async move {
            let request = GuildMoney::decode(&mut &frame.payload[..])?;
            deposit_gold(&context.state, request.guild, request.gold).await;
            Ok(())
        })
    }
}

/// `GD_GUILD_WITHDRAW_MONEY`: reserves the gold and asks the sending core to hand it out.
pub struct GuildWithdrawMoneyHandler;

impl FrameHandler for GuildWithdrawMoneyHandler {
    fn handle<'a>(&'a self, context: &'a HandlerContext, frame: DbFrame) -> BoxFuture<'a, Result<(), HandlerError>> {
        Box::pin(async move {
            let request = GuildMoney::decode(&mut &frame.payload[..])?;
            let decision = context.state.guilds.lock().expect("guilds poisoned").begin_withdraw(request.guild, request.gold);
            match decision {
                WithdrawDecision::Granted => {
                    context.peer.send_packet(db_to_game::GUILD_WITHDRAW_MONEY_GIVE, 0, &GuildMoneyWithdraw { guild: request.guild, change_gold: request.gold });
                }
                WithdrawDecision::UnknownGuild => error!(guild = request.guild, "No guild by id"),
                WithdrawDecision::NegativeAmount => warn!(guild = request.guild, gold = request.gold, "negative guild withdrawal refused"),
                WithdrawDecision::Insufficient => {}
            }
            Ok(())
        })
    }
}

/// `GD_GUILD_WITHDRAW_MONEY_GIVE_REPLY`: the core reports whether the gold reached the player.
pub struct GuildWithdrawMoneyReplyHandler;

impl FrameHandler for GuildWithdrawMoneyReplyHandler {
    fn handle<'a>(&'a self, context: &'a HandlerContext, frame: DbFrame) -> BoxFuture<'a, Result<(), HandlerError>> {
        Box::pin(async move {
            let reply = GuildMoneyWithdrawGiveReply::decode(&mut &frame.payload[..])?;
            let total = context.state.guilds.lock().expect("guilds poisoned").settle_withdraw(reply.guild, reply.give_success != 0, reply.change_gold);
            if let Some(total) = total {
                announce_money_change(&context.state, reply.guild, total).await;
            }
            Ok(())
        })
    }
}

/// `GD_REQ_CHANGE_GUILD_MASTER`: stores the new master and acknowledges to every core (an unknown guild is ignored).
pub struct GuildChangeMasterHandler;

impl FrameHandler for GuildChangeMasterHandler {
    fn handle<'a>(&'a self, context: &'a HandlerContext, frame: DbFrame) -> BoxFuture<'a, Result<(), HandlerError>> {
        Box::pin(async move {
            let request = ChangeGuildMaster::decode(&mut &frame.payload[..])?;
            let state = &context.state;
            if state.guilds.lock().expect("guilds poisoned").get(request.guild_id).is_none() {
                return Ok(());
            }
            if let Err(error) = state.guild_store.change_master(request.guild_id, request.id_from, request.id_to).await {
                error!(guild = request.guild_id, %error, "changing the guild master failed");
            }
            broadcast(state, db_to_game::ACK_CHANGE_GUILD_MASTER, &ChangeGuildMaster { guild_id: request.guild_id, id_from: 0, id_to: 0 }, None);
            Ok(())
        })
    }
}

/// Registers the guild handlers.
pub fn register(registry: &mut HandlerRegistry) {
    registry.register(game_to_db::GUILD_CREATE, GuildCreateHandler);
    registry.register(game_to_db::GUILD_ADD_MEMBER, GuildAddMemberHandler);
    registry.register(game_to_db::GUILD_REMOVE_MEMBER, GuildRemoveMemberHandler);
    registry.register(game_to_db::GUILD_CHANGE_GRADE, GuildChangeGradeHandler);
    registry.register(game_to_db::GUILD_SKILL_UPDATE, GuildSkillUpdateHandler);
    registry.register(game_to_db::GUILD_EXP_UPDATE, GuildExpUpdateHandler);
    registry.register(game_to_db::GUILD_CHANGE_MEMBER_DATA, GuildChangeMemberDataHandler);
    registry.register(game_to_db::GUILD_DISBAND, GuildDisbandHandler);
    registry.register(game_to_db::GUILD_CHANGE_LADDER_POINT, GuildChangeLadderPointHandler);
    registry.register(game_to_db::GUILD_USE_SKILL, GuildUseSkillHandler);
    registry.register(game_to_db::GUILD_DEPOSIT_MONEY, GuildDepositMoneyHandler);
    registry.register(game_to_db::GUILD_WITHDRAW_MONEY, GuildWithdrawMoneyHandler);
    registry.register(game_to_db::GUILD_WITHDRAW_MONEY_GIVE_REPLY, GuildWithdrawMoneyReplyHandler);
    registry.register(game_to_db::REQ_CHANGE_GUILD_MASTER, GuildChangeMasterHandler);
}

/// One timer pass (original `CGuildManager::Update`): wars end or start, guild skills whose cooldown ended
/// become usable again.
pub async fn run_guild_timers_once(state: &DbState) {
    super::guild_war::run_war_timers_once(state).await;
    let ready = state.guilds.lock().expect("guilds poisoned").take_ready_skills(unix_now());
    for (guild, skill_vnum) in ready {
        announce_skill_usable(state, guild, skill_vnum, true);
    }
}

/// Once per second (the original heartbeat): ends skill cooldowns.
pub async fn run_guild_timers(state: Arc<DbState>, mut shutdown: watch::Receiver<bool>) {
    let mut interval = tokio::time::interval(TIMER_INTERVAL);
    loop {
        tokio::select! {
            _ = interval.tick() => run_guild_timers_once(&state).await,
            changed = shutdown.changed() => {
                if changed.is_err() || *shutdown.borrow() {
                    return;
                }
            }
        }
    }
}
