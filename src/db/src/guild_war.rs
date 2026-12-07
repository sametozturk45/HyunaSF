//! Guild war bookkeeping (the war half of the original `CGuildManager`): open declarations, running wars,
//! the timers that end them or start waiting ones, and the penalty memory for repeated wars.
//!
//! Pure state with explicit time; SQL, packets and ladder settlement live in `handlers/guild_war.rs`.

use std::cmp::Reverse;
use std::collections::{BTreeMap, BinaryHeap};

use hyunasf_protocol::generated::constants::{GUILD_WAR_DURATION, GUILD_WAR_LADDER_HALF_PENALTY_TIME, GUILD_WAR_TYPE_FIELD};

/// Seconds a non-field war (battle, flag) may last before it is ended automatically.
const LONG_WAR_DURATION_SECONDS: i64 = 172_800;

/// An open declaration (the target has not answered yet).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Declaration {
    pub kind: u8,
    pub from: u32,
    pub to: u32,
    pub max_player: i32,
    pub max_score: i32,
}

/// A running war. Guilds are stored in ascending id order; `scores[0]` belongs to the lower id.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct War {
    pub kind: u8,
    pub guilds: [u32; 2],
    pub scores: [i32; 2],
    pub bet_scores: [i32; 2],
    pub max_player: i32,
    pub max_score: i32,
    /// Unix time at which the war ends by itself.
    pub end_time: i64,
    /// Reservation (with bets) this war was started from, if any.
    pub reservation: Option<u32>,
}

/// What a new war is made of.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct WarSpec {
    pub kind: u8,
    /// The two guilds in any order.
    pub guilds: [u32; 2],
    pub reservation: Option<u32>,
    pub max_player: i32,
    pub max_score: i32,
}

/// A war that starts after a short waiting period (reserved wars).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WaitingWar {
    pub kind: u8,
    pub guilds: [u32; 2],
    pub war_price: i32,
    pub initial_score: i32,
    pub reservation: Option<u32>,
    pub max_player: i32,
    pub max_score: i32,
}

/// New score numbers of one side, ready to be announced.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ScoreUpdate {
    pub score: i32,
    pub bet_score: i32,
}

fn ordered(first: u32, second: u32) -> (u32, u32) {
    if first > second { (second, first) } else { (first, second) }
}

#[derive(Default)]
pub struct GuildWarBoard {
    /// Declarations by (from, to). Only the pair identifies one; a repeat does not replace it.
    declarations: BTreeMap<(u32, u32), Declaration>,
    wars: BTreeMap<(u32, u32), War>,
    /// When each pair's last war ended (for the halved ladder gain of quick rematches).
    ended_at: BTreeMap<(u32, u32), i64>,
    waiting: BinaryHeap<Reverse<(i64, u64)>>,
    waiting_details: BTreeMap<u64, WaitingWar>,
    next_waiting_id: u64,
}

impl GuildWarBoard {
    /// Original `AddDeclare`: an existing declaration of the pair is kept.
    pub fn add_declaration(&mut self, declaration: Declaration) {
        self.declarations.entry((declaration.from, declaration.to)).or_insert(declaration);
    }

    /// Original `RemoveDeclare`: removes the declaration in either direction.
    pub fn remove_declaration(&mut self, from: u32, to: u32) {
        self.declarations.remove(&(from, to));
        self.declarations.remove(&(to, from));
    }

    pub fn declarations(&self) -> Vec<Declaration> {
        self.declarations.values().copied().collect()
    }

    /// Original `StartWar`: a field war lasts [`GUILD_WAR_DURATION`], every other kind two days.
    /// Starting an already running pair replaces its war.
    pub fn start_war(&mut self, spec: WarSpec, now: i64) {
        let WarSpec { kind, guilds: [first, second], reservation, max_player, max_score } = spec;
        let key = ordered(first, second);
        let duration = if u32::from(kind) == GUILD_WAR_TYPE_FIELD { i64::from(GUILD_WAR_DURATION) } else { LONG_WAR_DURATION_SECONDS };
        let war = War { kind, guilds: [key.0, key.1], scores: [0; 2], bet_scores: [0; 2], max_player, max_score, end_time: now + duration, reservation };
        self.wars.insert(key, war);
    }

    pub fn war(&self, first: u32, second: u32) -> Option<&War> {
        self.wars.get(&ordered(first, second))
    }

    /// Running wars in pair order.
    pub fn wars(&self) -> impl Iterator<Item = &War> {
        self.wars.values()
    }

    /// Original `UpdateScore`: adds the deltas to the side of `gaining` and returns that side's new numbers.
    /// `None` when the two guilds are not at war.
    pub fn update_score(&mut self, gaining: u32, opponent: u32, score_delta: i32, bet_delta: i32) -> Option<ScoreUpdate> {
        let war = self.wars.get_mut(&ordered(gaining, opponent))?;
        let side = usize::from(war.guilds[0] != gaining);
        war.scores[side] = war.scores[side].wrapping_add(score_delta);
        war.bet_scores[side] = war.bet_scores[side].wrapping_add(bet_delta);
        Some(ScoreUpdate { score: war.scores[side], bet_score: war.bet_scores[side] })
    }

    /// Original `RemoveWar`: the war is dropped and the pair's end time remembered.
    pub fn remove_war(&mut self, first: u32, second: u32, now: i64) -> Option<War> {
        let key = ordered(first, second);
        let war = self.wars.remove(&key)?;
        self.ended_at.insert(key, now);
        Some(war)
    }

    /// Original `IsHalfWinLadderPoint`: a pair that finished a war recently only earns half the ladder gain.
    pub fn is_rematch_penalty(&self, first: u32, second: u32, now: i64) -> bool {
        self.ended_at.get(&ordered(first, second)).is_some_and(|ended| ended + i64::from(GUILD_WAR_LADDER_HALF_PENALTY_TIME) > now)
    }

    /// Wars whose time ran out by `now`, in pair order.
    pub fn due_wars(&self, now: i64) -> Vec<(u32, u32)> {
        self.wars.iter().filter(|(_, war)| war.end_time <= now).map(|(key, _)| *key).collect()
    }

    /// Queues a war that starts at `start_at`.
    pub fn schedule_waiting_war(&mut self, start_at: i64, waiting: WaitingWar) {
        let id = self.next_waiting_id;
        self.next_waiting_id += 1;
        self.waiting.push(Reverse((start_at, id)));
        self.waiting_details.insert(id, waiting);
    }

    /// Waiting wars that are due, earliest first.
    pub fn take_due_waiting_wars(&mut self, now: i64) -> Vec<WaitingWar> {
        let mut due = Vec::new();
        while let Some(Reverse((start_at, id))) = self.waiting.peek().copied() {
            if start_at > now {
                break;
            }
            self.waiting.pop();
            due.extend(self.waiting_details.remove(&id));
        }
        due
    }
}

#[cfg(test)]
#[path = "../../../tests/unit/db/guild_war.rs"]
mod tests;
