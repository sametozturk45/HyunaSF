//! Guild bookkeeping of the db (the part of the original `CGuildManager` that is not about wars):
//! per-guild statistics (ladder, record, gold, level), the ladder ranking and the cooldown queue of guild skills.
//!
//! The guilds themselves (members, grades, skills) are written by the game cores; the db keeps the numbers it
//! needs to settle wars, to move gold and to tell the cores when a guild skill is usable again.

use std::cmp::Reverse;
use std::collections::{BTreeMap, BinaryHeap};

/// Guilds shown in the ladder ranking (`GUILD_RANK_MAX_NUM`); every other guild ranks as this value.
pub const GUILD_RANK_MAX_NUM: i32 = 20;

/// What the db remembers about one guild.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct GuildStats {
    pub name: String,
    pub ladder_point: i32,
    pub win: i32,
    pub draw: i32,
    pub loss: i32,
    pub gold: i32,
    pub level: i32,
}

/// New ladder numbers of a guild, ready to be announced (`DG_GUILD_LADDER`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct LadderSnapshot {
    pub ladder_point: i32,
    pub win: i32,
    pub draw: i32,
    pub loss: i32,
}

/// Answer of the first half of a gold withdrawal (the core hands out the gold, then confirms).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WithdrawDecision {
    UnknownGuild,
    /// The guild has less gold than requested; the original stays silent.
    Insufficient,
    /// A negative amount would add gold instead of taking it (the original accepted it).
    NegativeAmount,
    /// The gold was reserved; the core must be told to give it out.
    Granted,
}

/// Why the entry fee of a reserved war could not be taken.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EntryFeeRefusal {
    UnknownGuild,
    NotEnoughGold,
}

/// One finished war from a guild's point of view.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WarResult {
    Win,
    Draw,
    Loss,
}

/// A guild skill whose cooldown runs until `ready_at` (unix seconds).
type SkillCooldown = Reverse<(i64, u32, u32)>;

#[derive(Default)]
pub struct GuildRegistry {
    guilds: BTreeMap<u32, GuildStats>,
    /// Guild id -> rank (1 = best), only for the top guilds.
    ranking: BTreeMap<u32, i32>,
    skill_cooldowns: BinaryHeap<SkillCooldown>,
}

impl GuildRegistry {
    /// The guild's entry, created empty when it is not known yet (original `TouchGuild`).
    pub fn touch(&mut self, guild: u32) -> &mut GuildStats {
        self.guilds.entry(guild).or_default()
    }

    pub fn get(&self, guild: u32) -> Option<&GuildStats> {
        self.guilds.get(&guild)
    }

    /// Stores freshly read SQL values (original `ParseResult`).
    pub fn set_loaded(&mut self, guild: u32, stats: GuildStats) {
        *self.touch(guild) = stats;
    }

    /// Original `ChangeLadderPoint`: the ladder never drops below zero. `None` for an unknown guild.
    pub fn change_ladder_point(&mut self, guild: u32, change: i32) -> Option<LadderSnapshot> {
        let stats = self.guilds.get_mut(&guild)?;
        stats.ladder_point = stats.ladder_point.saturating_add(change).max(0);
        Some(LadderSnapshot { ladder_point: stats.ladder_point, win: stats.win, draw: stats.draw, loss: stats.loss })
    }

    /// Ladder points of a guild (0 when it is not known), as used to size the ladder gain and loss of a war.
    pub fn ladder_point_of(&self, guild: u32) -> i32 {
        self.guilds.get(&guild).map_or(0, |stats| stats.ladder_point)
    }

    /// Original `TakeBetPrice`: both guilds pay the fee or neither does. Returns the new gold of both.
    pub fn take_entry_fee(&mut self, first: u32, second: u32, fee: i32) -> Result<(i32, i32), EntryFeeRefusal> {
        let (Some(first_stats), Some(second_stats)) = (self.guilds.get(&first), self.guilds.get(&second)) else { return Err(EntryFeeRefusal::UnknownGuild) };
        if first_stats.gold < fee || second_stats.gold < fee {
            return Err(EntryFeeRefusal::NotEnoughGold);
        }
        let mut new_gold = [0; 2];
        for (slot, guild) in new_gold.iter_mut().zip([first, second]) {
            let stats = self.guilds.get_mut(&guild).expect("checked above");
            stats.gold -= fee;
            *slot = stats.gold;
        }
        Ok((new_gold[0], new_gold[1]))
    }

    /// Adds one war result to a guild's record and returns the new counter; `None` for an unknown guild.
    pub fn record_war_result(&mut self, guild: u32, result: WarResult) -> Option<i32> {
        let stats = self.guilds.get_mut(&guild)?;
        let counter = match result {
            WarResult::Win => &mut stats.win,
            WarResult::Draw => &mut stats.draw,
            WarResult::Loss => &mut stats.loss,
        };
        *counter = counter.saturating_add(1);
        Some(*counter)
    }

    /// Original `DepositMoney`: non-positive amounts and unknown guilds change nothing. Returns the new total.
    pub fn deposit(&mut self, guild: u32, gold: i32) -> Option<i32> {
        if gold <= 0 {
            return None;
        }
        let stats = self.guilds.get_mut(&guild)?;
        stats.gold = stats.gold.saturating_add(gold);
        Some(stats.gold)
    }

    /// First half of `WithdrawMoney`: the gold leaves the guild right away.
    pub fn begin_withdraw(&mut self, guild: u32, gold: i32) -> WithdrawDecision {
        let Some(stats) = self.guilds.get_mut(&guild) else { return WithdrawDecision::UnknownGuild };
        if gold < 0 {
            return WithdrawDecision::NegativeAmount;
        }
        if stats.gold < gold {
            return WithdrawDecision::Insufficient;
        }
        stats.gold -= gold;
        WithdrawDecision::Granted
    }

    /// `WithdrawMoneyReply`: a failed hand-out refunds the gold silently, a successful one announces the total.
    pub fn settle_withdraw(&mut self, guild: u32, success: bool, gold: i32) -> Option<i32> {
        let stats = self.guilds.get_mut(&guild)?;
        if success {
            Some(stats.gold)
        } else {
            // A refund is never negative, otherwise a forged reply could drain the treasury.
            stats.gold = stats.gold.saturating_add(gold.max(0));
            None
        }
    }

    /// Replaces the ranking with the top rows (guild ids ordered by ladder points, best first).
    ///
    /// DEVIATION-FREE QUIRK: the original meant to give equal ladder points the same rank, but it never
    /// updated its "last ladder point" variable, so every row ranks one lower than the previous one.
    pub fn set_ranking(&mut self, ordered_guilds: &[u32]) {
        self.ranking = ordered_guilds.iter().zip(1..).map(|(guild, rank)| (*guild, rank)).collect();
    }

    /// Rank of a guild; guilds outside the top list get [`GUILD_RANK_MAX_NUM`].
    pub fn ranking_of(&self, guild: u32) -> i32 {
        self.ranking.get(&guild).map_or(GUILD_RANK_MAX_NUM, |rank| (*rank).clamp(0, GUILD_RANK_MAX_NUM))
    }

    /// Forgets a disbanded guild: its statistics, its ranking entry and its running skill cooldowns.
    /// Returns whether the guild was known.
    pub fn remove(&mut self, guild: u32) -> bool {
        self.ranking.remove(&guild);
        self.skill_cooldowns.retain(|Reverse((_, cooldown_guild, _))| *cooldown_guild != guild);
        self.guilds.remove(&guild).is_some()
    }

    /// Starts a skill cooldown (original `UseSkill`).
    pub fn start_skill_cooldown(&mut self, now: i64, cooltime: u32, guild: u32, skill_vnum: u32) {
        self.skill_cooldowns.push(Reverse((now + i64::from(cooltime), guild, skill_vnum)));
    }

    /// Cooldowns that ended by `now`, in the order they ended: (guild, skill vnum).
    pub fn take_ready_skills(&mut self, now: i64) -> Vec<(u32, u32)> {
        let mut ready = Vec::new();
        while let Some(Reverse((ready_at, guild, skill_vnum))) = self.skill_cooldowns.peek().copied() {
            if ready_at > now {
                break;
            }
            self.skill_cooldowns.pop();
            ready.push((guild, skill_vnum));
        }
        ready
    }
}

#[cfg(test)]
#[path = "../../../tests/unit/db/guild.rs"]
mod tests;
