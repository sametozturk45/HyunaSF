//! Reserved guild wars (`guild_war_reservation`): a war announced a few minutes ahead on which players bet.
//!
//! Pure model of one reservation (its bets, who wins, what is paid out) plus the strength/handicap
//! calculation that decides the odds. SQL and packets live in `handlers/guild_reservation.rs`.

use std::collections::BTreeMap;

use hyunasf_poly::Poly;
use hyunasf_protocol::generated::tables::GuildWarReserve;

/// Guild "level points" by guild level 0..=20 (original `c_aiScoreByLevel`).
const SCORE_BY_LEVEL: [i32; 21] = [500, 500, 1000, 2000, 3000, 4000, 6000, 8000, 10000, 12000, 15000, 18000, 21000, 24000, 28000, 32000, 36000, 40000, 45000, 50000, 55000];
/// Guild "ranking points" by ladder rank 0..=20 (original `c_aiScoreByRanking`).
const SCORE_BY_RANKING: [i32; 21] = [0, 55000, 50000, 45000, 40000, 36000, 32000, 28000, 24000, 21000, 18000, 15000, 12000, 10000, 8000, 6000, 4000, 3000, 2000, 1000, 500];
/// Highest guild level.
const MAX_GUILD_LEVEL: i32 = 20;
/// Share of the pot the winning bettors split (the rest is the house's).
const PAYOUT_RATE: f64 = 0.9;

/// Seconds the original waits depending on the server locale: European locales use the long values.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct WarTimings {
    /// From the "wait start" announcement until the war starts.
    pub wait_start_seconds: i64,
    /// From the reservation until the war is due.
    pub reserve_seconds: u32,
}

impl WarTimings {
    /// Original `isEurope`, `GetGuildWarWaitStartDuration` and `GetGuildWarReserveSeconds`.
    pub fn for_locale(locale: &str) -> Self {
        let european = ["germany", "france", "italy", "spain", "uk", "turkey", "poland", "portugal", "greek"].contains(&locale);
        if european { Self { wait_start_seconds: 60, reserve_seconds: 180 } } else { Self { wait_start_seconds: 5, reserve_seconds: 10 } }
    }
}

/// What the strength formula is fed with for one guild.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct GuildStrengthInputs {
    pub level: i32,
    /// Ladder rank (1 = best, 20 = outside the top list).
    pub ranking: i32,
    pub average_member_level: i32,
    pub member_count: i32,
}

/// The two formulas that rate guilds against each other.
pub struct WarFormulas {
    power: Poly,
    handicap: Poly,
}

/// Strength of both guilds and the handicap the weaker side gets.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct WarOdds {
    pub power_first: i32,
    pub power_second: i32,
    pub handicap: i32,
}

impl WarFormulas {
    /// Analyzes both formulas; an unusable one is reported through the returned text and evaluates to 0.
    pub fn new(power: &str, handicap: &str) -> (Self, Vec<String>) {
        let mut problems = Vec::new();
        let mut analyze = |name: &str, formula: &str| {
            let mut poly = Poly::new();
            if !poly.analyze(formula) {
                problems.push(format!("cannot set {name} poly: {formula}"));
            }
            poly
        };
        let formulas = Self { power: analyze("power", power), handicap: analyze("handicap", handicap) };
        (formulas, problems)
    }

    fn power_of(&mut self, inputs: GuildStrengthInputs) -> i32 {
        let level_points = SCORE_BY_LEVEL[inputs.level.clamp(0, MAX_GUILD_LEVEL) as usize];
        let ranking_points = SCORE_BY_RANKING[inputs.ranking.clamp(0, 20) as usize];
        for (name, value) in [("lvp", level_points), ("rkp", ranking_points), ("alv", inputs.average_member_level), ("mc", inputs.member_count)] {
            self.power.set_var(name, f64::from(value));
        }
        self.power.eval() as i32
    }

    /// Original `ReserveWar` calculation: both strengths, then the handicap from (stronger, weaker).
    pub fn rate(&mut self, first: GuildStrengthInputs, second: GuildStrengthInputs) -> WarOdds {
        let power_first = self.power_of(first);
        let power_second = self.power_of(second);
        let (stronger, weaker) = if power_second > power_first { (power_second, power_first) } else { (power_first, power_second) };
        self.handicap.set_var("pA", f64::from(stronger));
        self.handicap.set_var("pB", f64::from(weaker));
        WarOdds { power_first, power_second, handicap: self.handicap.eval() as i32 }
    }
}

/// Why a bet was refused (the stake is returned to the bettor as an award).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BetRefusal {
    /// The guild is none of the two at war.
    InvalidGuild,
    AlreadyStarted,
    AlreadyBet,
}

/// Why a payout could not be computed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PayoutRefusal {
    /// Nobody bet on the winner.
    NoBetOnWinner,
}

/// One reservation with its bets.
#[derive(Debug, Clone)]
pub struct WarReservation {
    pub data: GuildWarReserve,
    /// Login -> (guild bet on, gold).
    bets: BTreeMap<String, (u32, u32)>,
    /// Minute countdown announced last (-1 = none yet).
    pub last_notice_minute: i32,
}

impl WarReservation {
    pub fn new(data: GuildWarReserve, bets: BTreeMap<String, (u32, u32)>) -> Self {
        Self { data, bets, last_notice_minute: -1 }
    }

    /// Bets in login order: (login, guild, gold).
    pub fn bets(&self) -> impl Iterator<Item = (&str, u32, u32)> {
        self.bets.iter().map(|(login, (guild, gold))| (login.as_str(), *guild, *gold))
    }

    /// Original `CGuildWarReserve::Bet` checks, before anything is stored.
    pub fn check_bet(&self, login: &str, guild: u32) -> Result<(), BetRefusal> {
        if self.data.guild_from != guild && self.data.guild_to != guild {
            return Err(BetRefusal::InvalidGuild);
        }
        if self.data.started {
            return Err(BetRefusal::AlreadyStarted);
        }
        if self.bets.contains_key(login) {
            return Err(BetRefusal::AlreadyBet);
        }
        Ok(())
    }

    /// Stores an accepted bet and adds it to the guild's total.
    pub fn record_bet(&mut self, login: &str, gold: u32, guild: u32) {
        if self.data.guild_from == guild {
            self.data.bet_from = self.data.bet_from.wrapping_add(gold);
        } else {
            self.data.bet_to = self.data.bet_to.wrapping_add(gold);
        }
        self.bets.insert(login.to_string(), (guild, gold));
    }

    /// A drawn or cancelled war returns every stake.
    pub fn refunds(&self) -> Vec<(String, u32)> {
        self.bets.iter().map(|(login, (_, gold))| (login.clone(), *gold)).collect()
    }

    /// Original `End`: the stronger guild must beat the weaker one by more than the handicap, otherwise the weaker wins.
    pub fn winner(&self, score_from: i32, score_to: i32) -> u32 {
        let data = &self.data;
        if data.power_from > data.power_to {
            if data.handicap > score_from.wrapping_sub(score_to) { data.guild_to } else { data.guild_from }
        } else if data.handicap > score_to.wrapping_sub(score_from) {
            data.guild_from
        } else {
            data.guild_to
        }
    }

    /// The winning bettors split 90 % of the whole pot in proportion to their stakes.
    pub fn payouts(&self, winner: u32) -> Result<Vec<(String, u32)>, PayoutRefusal> {
        let total = self.data.bet_from.wrapping_add(self.data.bet_to);
        let winner_total = if winner == self.data.guild_from { self.data.bet_from } else { self.data.bet_to };
        if winner_total == 0 {
            return Err(PayoutRefusal::NoBetOnWinner);
        }
        Ok(self
            .bets
            .iter()
            .filter(|(_, (guild, _))| *guild == winner)
            .map(|(login, (_, gold))| {
                let ratio = f64::from(*gold) / f64::from(winner_total);
                (login.clone(), (f64::from(total) * ratio * PAYOUT_RATE) as u32)
            })
            .collect())
    }
}

/// Reservations by id.
#[derive(Default)]
pub struct ReservationBook {
    reservations: BTreeMap<u32, WarReservation>,
}

impl ReservationBook {
    pub fn insert(&mut self, reservation: WarReservation) {
        self.reservations.insert(reservation.data.id, reservation);
    }

    pub fn get(&self, id: u32) -> Option<&WarReservation> {
        self.reservations.get(&id)
    }

    pub fn get_mut(&mut self, id: u32) -> Option<&mut WarReservation> {
        self.reservations.get_mut(&id)
    }

    pub fn remove(&mut self, id: u32) -> Option<WarReservation> {
        self.reservations.remove(&id)
    }

    pub fn ids(&self) -> Vec<u32> {
        self.reservations.keys().copied().collect()
    }

    /// Reservations that were not started yet, in id order.
    pub fn waiting(&self) -> impl Iterator<Item = &WarReservation> {
        self.reservations.values().filter(|reservation| !reservation.data.started)
    }
}

#[cfg(test)]
#[path = "../../../tests/unit/db/guild_reservation.rs"]
mod tests;
