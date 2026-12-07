//! Guild wars: `GD_GUILD_WAR` (declare, refuse, start, over, end, cancel, reserve) and `GD_GUILD_WAR_SCORE`,
//! the timers that end and start wars, and the replay of open wars to a registering core.

use futures::future::BoxFuture;
use hyunasf_protocol::db_frame::DbFrame;
use hyunasf_protocol::generated::common_packets::{GuildWar, GuildWarScore};
use hyunasf_protocol::generated::constants::{
    GUILD_WAR_CANCEL, GUILD_WAR_END, GUILD_WAR_TYPE_BATTLE, GUILD_WAR_ON_WAR, GUILD_WAR_OVER, GUILD_WAR_REFUSE, GUILD_WAR_RESERVE, GUILD_WAR_SEND_DECLARE, GUILD_WAR_WAIT_START,
};
use hyunasf_protocol::generated::game_to_db::Setup;
use hyunasf_protocol::generated::headers::{db_to_game, game_to_db};
use hyunasf_protocol::wire::WireCodec;
use tracing::{debug, error};

use super::guild::{broadcast, change_ladder_point, deposit_gold, refresh_ranking, unix_now};
use crate::dispatch::{FrameHandler, HandlerContext, HandlerError, HandlerRegistry};
use crate::guild::WarResult;
use crate::guild_war::{Declaration, ScoreUpdate, WaitingWar, War, WarSpec};
use crate::repository::guild::RecordColumn;
use crate::state::{DbState, PeerLifecycleListener};

/// Share of the loser's ladder points the winner gains and the loser loses.
const LADDER_GAIN_RATE: f64 = 0.05;
const LADDER_LOSS_RATE: f64 = 0.07;

/// Builds a war packet for a replay or an end announcement. The guilds keep the order they are given in.
///
/// DEVIATION (decided by the user): the original swapped the two guilds at random for every packet it built
/// this way (`FSendPeerWar`), so the direction of a replayed declaration was arbitrary.
pub(crate) fn peer_war_packet(kind: u8, war: u32, guild_from: u32, guild_to: u32, max_player: i32, max_score: i32) -> GuildWar {
    GuildWar { kind, war: war as u8, guild_from, guild_to, war_price: 0, initial_score: 0, max_player, max_score }
}

fn broadcast_score(state: &DbState, gaining: u32, opponent: u32, update: ScoreUpdate) {
    let packet = GuildWarScore { guild_gain_point: gaining, guild_opponent: opponent, score: update.score, bet_score: update.bet_score };
    broadcast(state, db_to_game::GUILD_WAR_SCORE, &packet, None);
}

/// Adds one result to a guild's record and stores the counter.
async fn record_result(state: &DbState, guild: u32, result: WarResult) {
    let counter = state.guilds.lock().expect("guilds poisoned").record_war_result(guild, result);
    let Some(counter) = counter else { return };
    let column = match result {
        WarResult::Win => RecordColumn::Win,
        WarResult::Draw => RecordColumn::Draw,
        WarResult::Loss => RecordColumn::Loss,
    };
    if let Err(error) = state.guild_store.save_record(guild, column, counter).await {
        error!(guild, %error, "saving the war record failed");
    }
}

/// Original `ProcessDraw`: both guilds get a draw and the ladder is re-announced unchanged.
async fn process_draw(state: &DbState, first: u32, second: u32) {
    debug!(first, second, "war ended in a draw");
    record_result(state, first, WarResult::Draw).await;
    record_result(state, second, WarResult::Draw).await;
    change_ladder_point(state, first, 0).await;
    change_ladder_point(state, second, 0).await;
    refresh_ranking(state).await;
}

/// Original `ProcessWinLose`: the winner gains 5 % of the loser's ladder points (half after a recent rematch),
/// the loser loses 7 %.
async fn process_win_lose(state: &DbState, winner: u32, loser: u32) {
    record_result(state, winner, WarResult::Win).await;
    record_result(state, loser, WarResult::Loss).await;
    let (points, penalty) = {
        let points = state.guilds.lock().expect("guilds poisoned").ladder_point_of(loser);
        (points, state.war_board.lock().expect("war board poisoned").is_rematch_penalty(winner, loser, unix_now()))
    };
    let mut gain = (f64::from(points) * LADDER_GAIN_RATE) as i32;
    let loss = (f64::from(points) * LADDER_LOSS_RATE) as i32;
    if penalty {
        gain /= 2;
    }
    debug!(winner, loser, gain, loss, "war ladder settlement");
    change_ladder_point(state, winner, gain).await;
    change_ladder_point(state, loser, -loss).await;
    refresh_ranking(state).await;
}

/// Original `WarEnd`: the higher score wins (equal scores or a forced end are a draw); every core is told the
/// war is over and the war is removed.
async fn war_end(state: &DbState, first: u32, second: u32, force_draw: bool) {
    let Some(war) = state.war_board.lock().expect("war board poisoned").war(first, second).cloned() else {
        error!(first, second, "GuildWar: war not exist or already ended");
        return;
    };
    let [low, high] = war.guilds;
    let (winner, loser) = if force_draw || war.scores[0] == war.scores[1] {
        (None, None)
    } else if war.scores[0] > war.scores[1] {
        (Some(low), Some(high))
    } else {
        (Some(high), Some(low))
    };
    match (winner, loser) {
        (Some(winner), Some(loser)) => process_win_lose(state, winner, loser).await,
        _ => process_draw(state, low, high).await,
    }
    broadcast(state, db_to_game::GUILD_WAR, &peer_war_packet(0, GUILD_WAR_END, low, high, war.max_player, war.max_score), None);
    state.war_board.lock().expect("war board poisoned").remove_war(low, high, unix_now());
}

/// Original `RecvWarOver`: a core reports the result. A draw splits the prize, otherwise the winner takes it.
async fn recv_war_over(state: &DbState, winner: u32, loser: u32, draw: bool, war_price: i32) {
    debug!(winner, loser, draw, war_price, "war over");
    let Some(war) = state.war_board.lock().expect("war board poisoned").war(winner, loser).cloned() else { return };
    if draw {
        deposit_gold(state, winner, war_price / 2).await;
        deposit_gold(state, loser, war_price / 2).await;
        process_draw(state, winner, loser).await;
    } else {
        deposit_gold(state, winner, war_price).await;
        process_win_lose(state, winner, loser).await;
    }
    // A reserved war settles its bets here: a draw returns the stakes, a battle pays the winners by the bet scores.
    // (Other war kinds and wars that merely run out of time never settled their bets in the original either.)
    if let Some(reservation) = war.reservation {
        if draw {
            super::guild_reservation::settle_draw(state, reservation).await;
        } else if u32::from(war.kind) == GUILD_WAR_TYPE_BATTLE {
            super::guild_reservation::settle_end(state, reservation, war.bet_scores[0], war.bet_scores[1]).await;
        }
    }
    state.war_board.lock().expect("war board poisoned").remove_war(winner, loser, unix_now());
}

/// `GD_GUILD_WAR`: the cores drive the war state machine, the db mirrors it and relays every step.
pub struct GuildWarHandler;

impl FrameHandler for GuildWarHandler {
    fn handle<'a>(&'a self, context: &'a HandlerContext, frame: DbFrame) -> BoxFuture<'a, Result<(), HandlerError>> {
        Box::pin(async move {
            let mut packet = GuildWar::decode(&mut &frame.payload[..])?;
            let state = &context.state;
            let (from, to) = (packet.guild_from, packet.guild_to);
            let now = unix_now();
            match u32::from(packet.war) {
                GUILD_WAR_SEND_DECLARE => {
                    state.war_board.lock().expect("war board poisoned").add_declaration(Declaration {
                        kind: packet.kind,
                        from,
                        to,
                        max_player: packet.max_player,
                        max_score: packet.max_score,
                    });
                }
                GUILD_WAR_REFUSE => state.war_board.lock().expect("war board poisoned").remove_declaration(from, to),
                GUILD_WAR_WAIT_START | GUILD_WAR_RESERVE => {
                    state.war_board.lock().expect("war board poisoned").remove_declaration(from, to);
                    packet.war = if super::guild_reservation::reserve_war(state, &packet).await { GUILD_WAR_RESERVE } else { GUILD_WAR_CANCEL } as u8;
                }
                GUILD_WAR_ON_WAR => {
                    let mut board = state.war_board.lock().expect("war board poisoned");
                    board.remove_declaration(from, to);
                    board.start_war(WarSpec { kind: packet.kind, guilds: [from, to], reservation: None, max_player: packet.max_player, max_score: packet.max_score }, now);
                }
                GUILD_WAR_OVER => {
                    // For this packet `kind` is not the war type: 1 means the war ended in a draw.
                    recv_war_over(state, from, to, packet.kind != 0, packet.war_price).await;
                }
                GUILD_WAR_END => {
                    // A forced end is a draw and is not relayed (the end announcement comes from `war_end`).
                    war_end(state, from, to, true).await;
                    return Ok(());
                }
                GUILD_WAR_CANCEL => {
                    let mut board = state.war_board.lock().expect("war board poisoned");
                    board.remove_declaration(from, to);
                    board.remove_war(from, to, now);
                }
                _ => {}
            }
            broadcast(state, db_to_game::GUILD_WAR, &packet, None);
            Ok(())
        })
    }
}

/// `GD_GUILD_WAR_SCORE`: adds to a side's score and announces the new numbers.
pub struct GuildWarScoreHandler;

impl FrameHandler for GuildWarScoreHandler {
    fn handle<'a>(&'a self, context: &'a HandlerContext, frame: DbFrame) -> BoxFuture<'a, Result<(), HandlerError>> {
        Box::pin(async move {
            let request = GuildWarScore::decode(&mut &frame.payload[..])?;
            let update = context.state.war_board.lock().expect("war board poisoned").update_score(request.guild_gain_point, request.guild_opponent, request.score, request.bet_score);
            match update {
                Some(update) => broadcast_score(&context.state, request.guild_gain_point, request.guild_opponent, update),
                None => error!(gaining = request.guild_gain_point, opponent = request.guild_opponent, "GuildWar: war not exist or already ended"),
            }
            Ok(())
        })
    }
}

/// Registers the war handlers.
pub fn register(registry: &mut HandlerRegistry) {
    registry.register(game_to_db::GUILD_WAR, GuildWarHandler);
    registry.register(game_to_db::GUILD_WAR_SCORE, GuildWarScoreHandler);
}

/// Starts one waiting war: it begins, its initial scores are applied and every core is told it is on.
async fn start_waiting_war(state: &DbState, waiting: WaitingWar) {
    let [first, second] = waiting.guilds;
    let now = unix_now();
    let updates = {
        let mut board = state.war_board.lock().expect("war board poisoned");
        board.start_war(WarSpec { kind: waiting.kind, guilds: [first, second], reservation: waiting.reservation, max_player: waiting.max_player, max_score: waiting.max_score }, now);
        if waiting.initial_score == 0 {
            Vec::new()
        } else {
            [(first, second), (second, first)].into_iter().filter_map(|(gaining, opponent)| board.update_score(gaining, opponent, waiting.initial_score, 0).map(|update| (gaining, opponent, update))).collect()
        }
    };
    for (gaining, opponent, update) in updates {
        broadcast_score(state, gaining, opponent, update);
    }
    let packet = GuildWar {
        kind: waiting.kind,
        war: GUILD_WAR_ON_WAR as u8,
        guild_from: first,
        guild_to: second,
        war_price: 0,
        initial_score: 0,
        max_player: waiting.max_player,
        max_score: waiting.max_score,
    };
    broadcast(state, db_to_game::GUILD_WAR, &packet, None);
    debug!(first, second, "waiting war started");
}

/// One timer pass of the war machinery: wars past their time end by score, waiting wars start.
pub async fn run_war_timers_once(state: &DbState) {
    super::guild_reservation::process_reservations(state).await;
    let now = unix_now();
    let due = state.war_board.lock().expect("war board poisoned").due_wars(now);
    for (first, second) in due {
        war_end(state, first, second, false).await;
    }
    let starting = state.war_board.lock().expect("war board poisoned").take_due_waiting_wars(now);
    for waiting in starting {
        start_waiting_war(state, waiting).await;
    }
}

/// Replays running wars and open declarations to a core that just registered (original
/// `CGuildManager::OnSetup`). The original also built score packets here but never sent them, so a
/// registering core learns scores only with the next change; that is kept.
pub struct GuildWarSetupListener;

impl PeerLifecycleListener for GuildWarSetupListener {
    fn on_peer_setup<'a>(&'a self, context: &'a HandlerContext, _setup: &'a Setup, _trailing: &'a [u8]) -> BoxFuture<'a, Result<(), HandlerError>> {
        Box::pin(async move {
            if context.peer.info().channel == 0 {
                return Ok(());
            }
            let (wars, declarations): (Vec<War>, Vec<Declaration>) = {
                let board = context.state.war_board.lock().expect("war board poisoned");
                (board.wars().cloned().collect(), board.declarations())
            };
            for war in wars {
                let packet = peer_war_packet(war.kind, GUILD_WAR_ON_WAR, war.guilds[0], war.guilds[1], war.max_player, war.max_score);
                context.peer.send_packet(db_to_game::GUILD_WAR, 0, &packet);
            }
            for declaration in declarations {
                let packet = peer_war_packet(declaration.kind, GUILD_WAR_SEND_DECLARE, declaration.from, declaration.to, declaration.max_player, declaration.max_score);
                context.peer.send_packet(db_to_game::GUILD_WAR, 0, &packet);
            }
            super::guild_reservation::replay_reservations(context);
            Ok(())
        })
    }
}
