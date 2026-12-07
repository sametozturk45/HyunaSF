//! `guild_war_reservation` and `guild_war_bet` tables.

use std::collections::BTreeMap;

use hyunasf_protocol::generated::tables::GuildWarReserve;
use sqlx::MySqlPool;

use super::columns::{signed, text_bytes};

/// Which reservations boot reads (the original ran two queries).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ReservationState {
    /// Started but without a winner: the db went down while the war was on.
    InterruptedWar,
    /// Not started yet.
    Waiting,
}

#[derive(Clone)]
pub struct GuildWarRepository {
    pool: MySqlPool,
    postfix: String,
}

impl GuildWarRepository {
    pub fn new(pool: MySqlPool, table_postfix: &str) -> Self {
        Self { pool, postfix: table_postfix.to_string() }
    }

    /// Reservations in one of the two boot states. `started` is always reported as false (the original did too).
    pub async fn load_reservations(&self, state: ReservationState) -> Result<Vec<GuildWarReserve>, sqlx::Error> {
        let condition = match state {
            ReservationState::InterruptedWar => "started=1 AND winner=-1",
            ReservationState::Waiting => "started=0",
        };
        let statement = format!(
            "SELECT CAST(id AS SIGNED), CAST(guild1 AS SIGNED), CAST(guild2 AS SIGNED), CAST(UNIX_TIMESTAMP(time) AS SIGNED), CAST(type AS SIGNED), \
             CAST(warprice AS SIGNED), CAST(initscore AS SIGNED), CAST(bet_from AS SIGNED), CAST(bet_to AS SIGNED), CAST(power1 AS SIGNED), \
             CAST(power2 AS SIGNED), CAST(handicap AS SIGNED), CAST(max_player AS SIGNED), CAST(max_score AS SIGNED) \
             FROM guild_war_reservation{} WHERE {condition}",
            self.postfix
        );
        let rows = sqlx::query(&statement).fetch_all(&self.pool).await?;
        rows.iter()
            .map(|row| {
                Ok(GuildWarReserve {
                    id: signed(row, 0)? as u32,
                    guild_from: signed(row, 1)? as u32,
                    guild_to: signed(row, 2)? as u32,
                    time: signed(row, 3)? as u32,
                    kind: signed(row, 4)? as u8,
                    war_price: signed(row, 5)? as i32,
                    initial_score: signed(row, 6)? as i32,
                    started: false,
                    bet_from: signed(row, 7)? as u32,
                    bet_to: signed(row, 8)? as u32,
                    power_from: signed(row, 9)? as i32,
                    power_to: signed(row, 10)? as i32,
                    handicap: signed(row, 11)? as i32,
                    max_player: signed(row, 12)? as i32,
                    max_score: signed(row, 13)? as i32,
                })
            })
            .collect()
    }

    /// Bets of a reservation: login -> (guild, gold).
    pub async fn load_bets(&self, reservation: u32) -> Result<BTreeMap<String, (u32, u32)>, sqlx::Error> {
        let statement = format!("SELECT login, CAST(guild AS SIGNED), CAST(COALESCE(gold, 0) AS SIGNED) FROM guild_war_bet{} WHERE war_id=?", self.postfix);
        let rows = sqlx::query(&statement).bind(reservation).fetch_all(&self.pool).await?;
        rows.iter()
            .map(|row| Ok((String::from_utf8_lossy(&text_bytes(row, 0)?).into_owned(), (signed(row, 1)? as u32, signed(row, 2)? as u32))))
            .collect()
    }

    /// Stores a new reservation due at `due_time` (unix seconds) and returns its id (0 when nothing was inserted).
    pub async fn insert_reservation(&self, reservation: &GuildWarReserve) -> Result<u32, sqlx::Error> {
        let statement = format!(
            "INSERT INTO guild_war_reservation{} (guild1, guild2, time, type, warprice, initscore, power1, power2, handicap, max_player, max_score) \
             VALUES(?, ?, FROM_UNIXTIME(?), ?, ?, ?, ?, ?, ?, ?, ?)",
            self.postfix
        );
        let result = sqlx::query(&statement)
            .bind(reservation.guild_from)
            .bind(reservation.guild_to)
            .bind(reservation.time)
            .bind(reservation.kind)
            .bind(reservation.war_price)
            .bind(reservation.initial_score)
            .bind(reservation.power_from)
            .bind(reservation.power_to)
            .bind(reservation.handicap)
            .bind(reservation.max_player)
            .bind(reservation.max_score)
            .execute(&self.pool)
            .await?;
        Ok(if result.rows_affected() == 0 { 0 } else { u32::try_from(result.last_insert_id()).unwrap_or(0) })
    }

    /// Stores a bet; `false` when the row was not inserted.
    pub async fn insert_bet(&self, reservation: u32, login: &str, gold: u32, guild: u32) -> Result<bool, sqlx::Error> {
        let statement = format!("INSERT INTO guild_war_bet{} (war_id, login, gold, guild) VALUES(?, ?, ?, ?)", self.postfix);
        let result = sqlx::query(&statement).bind(reservation).bind(login).bind(gold).bind(guild).execute(&self.pool).await?;
        Ok(result.rows_affected() > 0)
    }

    pub async fn save_bet_totals(&self, reservation: u32, bet_from: u32, bet_to: u32) -> Result<(), sqlx::Error> {
        let statement = format!("UPDATE guild_war_reservation{} SET bet_from=?, bet_to=? WHERE id=?", self.postfix);
        sqlx::query(&statement).bind(bet_from).bind(bet_to).bind(reservation).execute(&self.pool).await?;
        Ok(())
    }

    pub async fn mark_started(&self, reservation: u32) -> Result<(), sqlx::Error> {
        let statement = format!("UPDATE guild_war_reservation{} SET started=1 WHERE id=?", self.postfix);
        sqlx::query(&statement).bind(reservation).execute(&self.pool).await?;
        Ok(())
    }

    /// A drawn or cancelled reservation: started, winner 0.
    pub async fn mark_drawn(&self, reservation: u32) -> Result<(), sqlx::Error> {
        let statement = format!("UPDATE guild_war_reservation{} SET started=1, winner=0 WHERE id=?", self.postfix);
        sqlx::query(&statement).bind(reservation).execute(&self.pool).await?;
        Ok(())
    }

    pub async fn save_result(&self, reservation: u32, winner: u32, score_from: i32, score_to: i32) -> Result<(), sqlx::Error> {
        let statement = format!("UPDATE guild_war_reservation{} SET started=1, winner=?, result1=?, result2=? WHERE id=?", self.postfix);
        sqlx::query(&statement).bind(winner).bind(score_from).bind(score_to).bind(reservation).execute(&self.pool).await?;
        Ok(())
    }
}
