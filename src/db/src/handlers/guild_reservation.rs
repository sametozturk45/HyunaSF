//! Reserved guild wars: creating a reservation (with the strength/handicap rating), the countdown notices, the
//! hand-over to a real war, bets, and the settlement (refunds or winnings) once the war is over.

use bytes::Bytes;
use futures::future::BoxFuture;
use hyunasf_protocol::db_frame::DbFrame;
use hyunasf_protocol::generated::common_packets::GuildWar;
use hyunasf_protocol::generated::constants::GUILD_WAR_WAIT_START;
use hyunasf_protocol::generated::game_to_db::GuildWarBet;
use hyunasf_protocol::generated::headers::db_to_game;
use hyunasf_protocol::generated::tables::GuildWarReserve;
use hyunasf_protocol::wire::{FixedCString, WireCodec};
use tracing::{debug, error, info, warn};

use super::guild::{announce_money_change, broadcast, deposit_gold, unix_now};
use super::guild_war::peer_war_packet;
use crate::dispatch::{FrameHandler, HandlerContext, HandlerError};
use crate::guild::EntryFeeRefusal;
use crate::guild_reservation::{BetRefusal, GuildStrengthInputs, PayoutRefusal, WarReservation};
use crate::guild_war::WaitingWar;
use crate::repository::guild_war::ReservationState;
use crate::state::DbState;

/// A reservation turns into a war this long before its due time starts being announced.
const ANNOUNCE_WINDOW_SECONDS: i64 = 1800;
/// Longest notice text (original buffer of 255 characters).
const NOTICE_MAX_LENGTH: usize = 255;

/// Tells every core a text notice (original `SendNotice`; the packet is the NUL terminated text).
pub(crate) fn broadcast_notice(state: &DbState, text: &str) {
    let mut payload: Vec<u8> = text.bytes().take(NOTICE_MAX_LENGTH).collect();
    payload.push(0);
    state.peers.forward(db_to_game::NOTICE, &Bytes::from(payload), None, 0);
}

/// Queues a refund or winnings for a bettor (delivered into their mall by the item award system).
async fn award_gold(state: &DbState, login: &str, gold: u32) {
    if let Err(error) = state.item_award_store.insert_gold_award(login, gold).await {
        error!(login, gold, %error, "queueing the war bet award failed");
    }
}

/// Strength inputs of a guild: level and rank from memory, member data from SQL.
async fn strength_inputs(state: &DbState, guild: u32) -> GuildStrengthInputs {
    let (level, ranking) = {
        let mut registry = state.guilds.lock().expect("guilds poisoned");
        let level = registry.touch(guild).level;
        (level, registry.ranking_of(guild))
    };
    let average_member_level = state.guild_store.average_member_level(guild).await.unwrap_or_else(|error| {
        warn!(guild, %error, "reading the average member level failed");
        0
    });
    let member_count = state.guild_store.member_count(guild).await.unwrap_or_else(|error| {
        warn!(guild, %error, "reading the member count failed");
        0
    });
    GuildStrengthInputs { level, ranking, average_member_level, member_count }
}

/// Original `ReserveWar`: takes the entry fee, rates both guilds, stores the reservation and tells every core.
/// Returns whether the reservation exists now (otherwise the cores are told the war is cancelled).
pub(crate) async fn reserve_war(state: &DbState, packet: &GuildWar) -> bool {
    let (first, second) = if packet.guild_from > packet.guild_to { (packet.guild_to, packet.guild_from) } else { (packet.guild_from, packet.guild_to) };

    let fee_taken = packet.war_price > 0;
    if fee_taken {
        let outcome = state.guilds.lock().expect("guilds poisoned").take_entry_fee(first, second, packet.war_price);
        match outcome {
            Ok((first_gold, second_gold)) => {
                announce_money_change(state, first, first_gold).await;
                announce_money_change(state, second, second_gold).await;
            }
            Err(EntryFeeRefusal::UnknownGuild) => {
                debug!(first, second, "TakeBetPrice: guild not exist");
                return false;
            }
            Err(EntryFeeRefusal::NotEnoughGold) => {
                debug!(first, second, "TakeBetPrice: not enough gold");
                return false;
            }
        }
    }

    let inputs = (strength_inputs(state, first).await, strength_inputs(state, second).await);
    let odds = state.war_formulas.lock().expect("war formulas poisoned").rate(inputs.0, inputs.1);
    info!(first, second, power_first = odds.power_first, power_second = odds.power_second, handicap = odds.handicap, "guild war rated");

    let mut reservation = GuildWarReserve {
        id: 0,
        guild_from: first,
        guild_to: second,
        time: u32::try_from(unix_now()).unwrap_or(u32::MAX).saturating_add(state.war_timings.reserve_seconds),
        kind: packet.kind,
        war_price: packet.war_price,
        initial_score: packet.initial_score,
        started: false,
        bet_from: 0,
        bet_to: 0,
        power_from: odds.power_first,
        power_to: odds.power_second,
        handicap: odds.handicap,
        max_player: packet.max_player,
        max_score: packet.max_score,
    };
    let id = match state.guild_war_store.insert_reservation(&reservation).await {
        Ok(id) if id != 0 => id,
        outcome => {
            error!(first, second, ?outcome, "GuildWar: cannot insert row");
            // The original kept the entry fee although no reservation exists; giving it back is the only sane outcome.
            if fee_taken {
                deposit_gold(state, first, packet.war_price).await;
                deposit_gold(state, second, packet.war_price).await;
            }
            return false;
        }
    };
    reservation.id = id;
    state.war_reservations.lock().expect("war reservations poisoned").insert(WarReservation::new(reservation.clone(), Default::default()));
    broadcast(state, db_to_game::GUILD_WAR_RESERVE_ADD, &reservation, None);
    true
}

/// `GD_GUILD_WAR_BET`: a bet on a reservation. Refused bets give the stake back.
pub struct GuildWarBetHandler;

impl FrameHandler for GuildWarBetHandler {
    fn handle<'a>(&'a self, context: &'a HandlerContext, frame: DbFrame) -> BoxFuture<'a, Result<(), HandlerError>> {
        Box::pin(async move {
            let request = GuildWarBet::decode(&mut &frame.payload[..])?;
            place_bet(&context.state, &request).await;
            Ok(())
        })
    }
}

async fn place_bet(state: &DbState, request: &GuildWarBet) {
    let login = request.login.to_text_lossy();
    let check = state.war_reservations.lock().expect("war reservations poisoned").get(request.war_id).map(|reservation| reservation.check_bet(&login, request.guild));
    match check {
        None => {
            debug!(war_id = request.war_id, "WAR_RESERVE: Bet: cannot find reserve war");
            return award_gold(state, &login, request.gold).await;
        }
        Some(Err(refusal @ (BetRefusal::InvalidGuild | BetRefusal::AlreadyStarted | BetRefusal::AlreadyBet))) => {
            debug!(war_id = request.war_id, %login, ?refusal, "WAR_RESERVE: Bet refused");
            return award_gold(state, &login, request.gold).await;
        }
        Some(Ok(())) => {}
    }
    match state.guild_war_store.insert_bet(request.war_id, &login, request.gold, request.guild).await {
        Ok(true) => {}
        outcome => {
            debug!(war_id = request.war_id, %login, ?outcome, "GuildWarReserve::Bet: cannot insert row to guild_war_bet table");
            return award_gold(state, &login, request.gold).await;
        }
    }
    let data = {
        let mut book = state.war_reservations.lock().expect("war reservations poisoned");
        let Some(reservation) = book.get_mut(request.war_id) else { return };
        reservation.record_bet(&login, request.gold, request.guild);
        reservation.data.clone()
    };
    broadcast(state, db_to_game::GUILD_WAR_RESERVE_ADD, &data, None);
    if let Err(error) = state.guild_war_store.save_bet_totals(data.id, data.bet_from, data.bet_to).await {
        error!(war_id = data.id, %error, "saving the bet totals failed");
    }
    broadcast(state, db_to_game::GUILD_WAR_BET, request, None);
}

/// Original `ProcessReserveWar` (every tick): reservations inside the announcement window count down with a
/// notice per minute; a reservation that is due is handed over to a waiting war.
pub(crate) async fn process_reservations(state: &DbState) {
    let now = unix_now();
    let mut due = Vec::new();
    let mut notices = Vec::new();
    {
        let mut book = state.war_reservations.lock().expect("war reservations poisoned");
        for id in book.ids() {
            let Some(reservation) = book.get_mut(id) else { continue };
            let data = &mut reservation.data;
            let seconds_left = i64::from(data.time) - now;
            if data.started || seconds_left > ANNOUNCE_WINDOW_SECONDS {
                continue;
            }
            let minutes = (seconds_left as f64 / 60.0).ceil() as i32;
            if minutes <= 0 {
                data.started = true;
                due.push(data.clone());
            } else if minutes != reservation.last_notice_minute {
                reservation.last_notice_minute = minutes;
                notices.push((data.guild_from, data.guild_to, minutes));
            }
        }
    }
    for (first, second, minutes) in notices {
        let (first_name, second_name) = {
            let mut registry = state.guilds.lock().expect("guilds poisoned");
            (registry.touch(first).name.clone(), registry.touch(second).name.clone())
        };
        broadcast_notice(state, &format!("The war between {first_name} and {second_name} will start after {minutes} minutes!"));
    }
    for reservation in due {
        start_reserved_war(state, &reservation, now).await;
    }
}

/// A due reservation: marked started, withdrawn from the cores, and the real war is queued to begin shortly.
async fn start_reserved_war(state: &DbState, reservation: &GuildWarReserve, now: i64) {
    if let Err(error) = state.guild_war_store.mark_started(reservation.id).await {
        error!(war_id = reservation.id, %error, "marking the reservation started failed");
    }
    state.peers.forward(db_to_game::GUILD_WAR_RESERVE_DEL, &Bytes::from(reservation.id.to_le_bytes().to_vec()), None, 0);
    state.war_board.lock().expect("war board poisoned").schedule_waiting_war(
        now + state.war_timings.wait_start_seconds,
        WaitingWar {
            kind: reservation.kind,
            guilds: [reservation.guild_from, reservation.guild_to],
            war_price: reservation.war_price,
            initial_score: reservation.initial_score,
            reservation: Some(reservation.id),
            max_player: reservation.max_player,
            max_score: reservation.max_score,
        },
    );
    let packet = GuildWar {
        kind: reservation.kind,
        war: GUILD_WAR_WAIT_START as u8,
        guild_from: reservation.guild_from,
        guild_to: reservation.guild_to,
        war_price: reservation.war_price,
        initial_score: reservation.initial_score,
        max_player: reservation.max_player,
        max_score: reservation.max_score,
    };
    broadcast(state, db_to_game::GUILD_WAR, &packet, None);
}

/// A drawn war (or a reservation that can no longer happen): every stake is returned.
pub(crate) async fn settle_draw(state: &DbState, reservation_id: u32) {
    if let Err(error) = state.guild_war_store.mark_drawn(reservation_id).await {
        error!(war_id = reservation_id, %error, "marking the reservation drawn failed");
    }
    let removed = state.war_reservations.lock().expect("war reservations poisoned").remove(reservation_id);
    let Some(reservation) = removed else { return };
    debug!(war_id = reservation_id, "WAR_REWARD: Draw");
    for (login, gold) in reservation.refunds() {
        award_gold(state, &login, gold).await;
    }
}

/// The war of a reservation ended with these bet scores: the handicap decides the winner, whose bettors split the pot.
pub(crate) async fn settle_end(state: &DbState, reservation_id: u32, score_from: i32, score_to: i32) {
    let removed = state.war_reservations.lock().expect("war reservations poisoned").remove(reservation_id);
    let Some(reservation) = removed else { return };
    let winner = reservation.winner(score_from, score_to);
    debug!(war_id = reservation_id, score_from, score_to, winner, "WAR_REWARD: End");
    if let Err(error) = state.guild_war_store.save_result(reservation_id, winner, score_from, score_to).await {
        error!(war_id = reservation_id, %error, "saving the reservation result failed");
    }
    if reservation.bets().next().is_none() {
        return;
    }
    match reservation.payouts(winner) {
        Ok(payouts) => {
            for (login, gold) in payouts {
                award_gold(state, &login, gold).await;
            }
        }
        Err(PayoutRefusal::NoBetOnWinner) => error!(war_id = reservation_id, "WAR_REWARD: total bet money on winner is zero"),
    }
}

/// Boot (original `BootReserveWar`): reservations of a war that was running when the db went down, and waiting ones
/// that are already overdue, are drawn (stakes returned); the others are kept with their bets.
pub async fn boot_reservations(state: &DbState) -> Result<(), sqlx::Error> {
    let now = unix_now();
    for reservation_state in [ReservationState::InterruptedWar, ReservationState::Waiting] {
        for data in state.guild_war_store.load_reservations(reservation_state).await? {
            let bets = state.guild_war_store.load_bets(data.id).await?;
            let overdue = i64::from(data.time) - now < 0;
            let reservation = WarReservation::new(data, bets);
            if reservation_state == ReservationState::InterruptedWar || overdue {
                info!(war_id = reservation.data.id, interrupted = reservation_state == ReservationState::InterruptedWar, "reservation is cancelled at boot");
                if let Err(error) = state.guild_war_store.mark_drawn(reservation.data.id).await {
                    error!(war_id = reservation.data.id, %error, "marking the reservation drawn failed");
                }
                for (login, gold) in reservation.refunds() {
                    award_gold(state, &login, gold).await;
                }
            } else {
                state.war_reservations.lock().expect("war reservations poisoned").insert(reservation);
            }
        }
    }
    Ok(())
}

/// Replays the waiting reservations and their bets to a registering core (original `CGuildWarReserve::OnSetup`).
pub(crate) fn replay_reservations(context: &HandlerContext) {
    let reservations: Vec<WarReservation> = context.state.war_reservations.lock().expect("war reservations poisoned").waiting().cloned().collect();
    for reservation in reservations {
        let data = &reservation.data;
        let packet = peer_war_packet(data.kind, hyunasf_protocol::generated::constants::GUILD_WAR_RESERVE, data.guild_from, data.guild_to, data.max_player, data.max_score);
        context.peer.send_packet(db_to_game::GUILD_WAR, 0, &packet);
        context.peer.send_packet(db_to_game::GUILD_WAR_RESERVE_ADD, 0, data);
        for (login, guild, gold) in reservation.bets() {
            let bet = GuildWarBet { war_id: data.id, login: FixedCString::from_text(login), gold, guild };
            context.peer.send_packet(db_to_game::GUILD_WAR_BET, 0, &bet);
        }
    }
}
