//! Monarchy state of the db (original `CMonarch`): the current monarch and treasury of each empire, the
//! candidates of the running election and the votes already cast.
//!
//! The monarch info is also what `DG_BOOT` hands to a booting core, so it lives here (not in the boot
//! tables) once the db runs.

use std::collections::BTreeMap;

use hyunasf_protocol::generated::tables::{MonarchInfo, TMonarchCandidacy};
use hyunasf_protocol::wire::FixedCString;

/// Treasury ceiling: a deposit that would exceed it is ignored.
pub const MONARCH_MONEY_LIMIT: i64 = 2_000_000_000;

/// Empires (index 0 is "no empire" but exists in the original's arrays).
const EMPIRE_SLOTS: usize = 4;

/// Result of a treasury deposit.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Deposit {
    /// Stored; the new total.
    Stored(i64),
    /// Ignored because the treasury would pass [`MONARCH_MONEY_LIMIT`].
    OverLimit,
    UnknownEmpire,
}

#[derive(Default)]
pub struct MonarchBook {
    info: MonarchInfo,
    candidates: Vec<TMonarchCandidacy>,
    /// Voter -> who they voted for.
    votes: BTreeMap<u32, u32>,
}

fn slot(empire: i32) -> Option<usize> {
    usize::try_from(empire).ok().filter(|index| *index < EMPIRE_SLOTS)
}

impl MonarchBook {
    /// Starts from what boot read.
    pub fn load(&mut self, info: MonarchInfo, candidates: Vec<TMonarchCandidacy>) {
        self.info = info;
        self.candidates = candidates;
    }

    /// Current monarch of every empire.
    pub fn info(&self) -> &MonarchInfo {
        &self.info
    }

    pub fn candidates(&self) -> &[TMonarchCandidacy] {
        &self.candidates
    }

    /// Takes over rows read from SQL: only empires that have a monarch there are overwritten
    /// (original `LoadMonarch` never cleared the others).
    pub fn merge_loaded(&mut self, loaded: &MonarchInfo) {
        for index in 0..EMPIRE_SLOTS {
            if loaded.pid[index] != 0 {
                self.info.pid[index] = loaded.pid[index];
                self.info.name[index] = loaded.name[index];
                self.info.money[index] = loaded.money[index];
                self.info.date[index] = loaded.date[index];
            }
        }
    }

    /// Records a vote; `false` when `voter` already voted.
    pub fn vote(&mut self, voter: u32, selected: u32) -> bool {
        if self.votes.contains_key(&voter) {
            return false;
        }
        self.votes.insert(voter, selected);
        true
    }

    /// Registers a candidate; `false` when the player already is one.
    pub fn add_candidate(&mut self, pid: u32, name: &[u8]) -> bool {
        if self.candidates.iter().any(|candidate| candidate.pid == pid) {
            return false;
        }
        self.candidates.push(TMonarchCandidacy { pid, name: FixedCString::from_bytes(name), date: FixedCString::default() });
        true
    }

    /// Removes the candidate with this name; returns its player id.
    pub fn remove_candidate(&mut self, name: &[u8]) -> Option<u32> {
        let wanted = FixedCString::<32>::from_bytes(name);
        let position = self.candidates.iter().position(|candidate| candidate.name.as_bytes() == wanted.as_bytes())?;
        Some(self.candidates.remove(position).pid)
    }

    pub fn is_monarch(&self, empire: i32, pid: u32) -> bool {
        slot(empire).is_some_and(|index| self.info.pid[index] == pid)
    }

    /// Adds to the treasury.
    pub fn add_money(&mut self, empire: i32, money: i64) -> Deposit {
        let Some(index) = slot(empire) else { return Deposit::UnknownEmpire };
        if self.info.money[index].saturating_add(money) > MONARCH_MONEY_LIMIT {
            return Deposit::OverLimit;
        }
        self.info.money[index] += money;
        Deposit::Stored(self.info.money[index])
    }

    /// Takes from the treasury; `None` when there is not enough (or no such empire).
    pub fn dec_money(&mut self, empire: i32, money: i64) -> Option<i64> {
        let index = slot(empire)?;
        if self.info.money[index] - money < 0 {
            return None;
        }
        self.info.money[index] -= money;
        Some(self.info.money[index])
    }

    /// Like [`Self::dec_money`] but only the monarch of the empire may take, and the same amount must be there.
    pub fn take_money(&mut self, empire: i32, pid: u32, money: i64) -> Option<i64> {
        if !self.is_monarch(empire, pid) {
            return None;
        }
        self.dec_money(empire, money)
    }

    /// A GM crowns a player: pid, name and money (the player's gold) are replaced.
    pub fn crown(&mut self, empire: usize, pid: u32, name: &[u8], money: i64) {
        if empire < EMPIRE_SLOTS {
            self.info.pid[empire] = pid;
            self.info.name[empire] = FixedCString::from_bytes(name);
            self.info.money[empire] = money;
        }
    }

    /// The empire (1..=3) whose monarch has this name.
    pub fn empire_of_monarch(&self, name: &[u8]) -> Option<usize> {
        let wanted = FixedCString::<32>::from_bytes(name);
        (1..EMPIRE_SLOTS).find(|index| self.info.name[*index].as_bytes() == wanted.as_bytes())
    }

    /// Dethrones an empire's monarch.
    pub fn dethrone(&mut self, empire: usize) {
        if empire < EMPIRE_SLOTS {
            self.info.name[empire] = FixedCString::default();
            self.info.money[empire] = 0;
            self.info.pid[empire] = 0;
        }
    }
}

#[cfg(test)]
#[path = "../../../tests/unit/db/monarch.rs"]
mod tests;
